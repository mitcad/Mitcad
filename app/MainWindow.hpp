// SPDX-License-Identifier: MIT
#pragma once

#include <array>
#include <deque>
#include <functional>
#include <memory>
#include <optional>
#include <string>
#include <tuple>
#include <utility>
#include <vector>

#include <QByteArray>
#include <QByteArrayView>
#include <QColor>
#include <QDialog>
#include <QElapsedTimer>
#include <QHash>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QKeySequence>
#include <QList>
#include <QMainWindow>
#include <QPixmap>
#include <QPoint>
#include <QPointF>
#include <QPointer>
#include <QRect>
#include <QSet>
#include <QSize>
#include <QString>
#include <QStringList>

#include <Bnd_Box.hxx>
#include <gp.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "DragPreviewTurn.hpp"
#include "OcctViewer.hpp"
#include "browser/BrowserPanel.hpp"
#include "browser/DocumentHost.hpp"
#include "browser/DocumentSnapshot.hpp"
#include "files/ChangedLinks.hpp"
#include "cam/CamPlayback.hpp"
#include "cam/CamSection.hpp"
#include "cam/CamStock.hpp"
#include "cam/CamToolpaths.hpp"
#include "commands/MeasureHistory.hpp"
#include "commands/PointCloudTools.hpp"
#include "files/ProjectDialogs.hpp"
#include "files/Projects.hpp"
#include "files/WorkTime.hpp"
#include "framework/BodyCycle.hpp"
#include "framework/BusyTurns.hpp"
#include "framework/CommandLayout.hpp"
#include "framework/CommandSession.hpp"
#include "framework/DesignWindows.hpp"
#include "framework/DialogFolders.hpp"
#include "framework/DocumentSession.hpp"
#include "framework/RollReads.hpp"
#include "framework/GroupSeeThrough.hpp"
#include "framework/ItemProfileFaces.hpp"
#include "framework/MessageButton.hpp"
#include "framework/MessageLog.hpp"
#include "framework/ModelWorker.hpp"
#include "framework/NoticePlaces.hpp"
#include "framework/SelectionCardFields.hpp"
#include "framework/SelectionCardReads.hpp"
#include "framework/SelectionPasses.hpp"
#include "framework/SelectionStep.hpp"
#include "framework/SelectionTotals.hpp"
#include "framework/SurroundingReveals.hpp"
#include "motion/MovementLevels.hpp"
#include "framework/UndoSteps.hpp"
#include "framework/ViewWait.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad_bridge/lib.h"
#include "projects/ProjectPicker.hpp"
#include "report/ReportText.hpp"
#include "rust/cxx.h"
#include "sketch/SketchController.hpp"
#include "tutorials/TutorialPlace.hpp"
#include "view/CommandSketches.hpp"
#include "view/CommentImages.hpp"
#include "view/DatumHandles.hpp"
#include "view/Decals.hpp"
#include "view/ImageReferences.hpp"
#include "view/PointClouds.hpp"
#include "view/PointCloudDisplay.hpp"
#include "view/OriginPreference.hpp"
#include "view/PickFaceView.hpp"
#include "view/ThreadRings.hpp"
// The Simulate workspace's results shown (mitcad#1335).
#include "simulate/SimulationResults.hpp"
// Modal and buckling results: the mode shapes animated (mitcad#3276).
#include "simulate/ModeShapes.hpp"
// Nonlinear results: the load steps animated (mitcad#3279).
#include "simulate/NonlinearSteps.hpp"
// The flow studies' shared base (mitcad#6074).
#include "simulate/FlowStudyPanels.hpp"
// An airflow study's wind in the view (mitcad#6076).
#include "simulate/SimulationGlyphs.hpp"
#include "simulate/FlightMath.hpp"

class QTemporaryDir;
class QAction;
class QCloseEvent;
class QDockWidget;
class QDragEnterEvent;
class QDragMoveEvent;
class QDropEvent;
class QElapsedTimer;
class QGridLayout;
class QLabel;
class QKeyEvent;
class QMenu;
class QPalette;
class QPrinter;
class QResizeEvent;
class QStackedWidget;
class QThread;
class QTimer;
class QToolButton;
class QUrl;

namespace mitcad {

namespace cam {
struct EdgeFill;
}
namespace simulate {
class ReportPages;
struct ReportInclude;
struct ReportPicture;
struct ResultCurve;
struct ElementReading; // simulate/ResultsReading.hpp
} // namespace simulate

class CommandRegistry;
class WindowManager;

// Whether a menu's or a submenu's key in the layout ("FILE", "STANDARD
// VIEWS") has a title of its own to translate (mitcad#1951).
bool hasMenuTitle(const QString& key);
// A menu's or a submenu's title as the menu bar shows it, with its
// mnemonic's "&" ("&Tools"); empty for a key without one (the command
// search's place line, mitcad#1983).
QString menuCaption(const QString& key);
// The default layout's coverage (mitcad#1951, ctest app.layout_coverage):
// every command of `registry` placed in it or listed as on no toolbar,
// every command id in it registered (but its optional ones), every group,
// submenu and menu key with a caption, every extra one the code provides,
// every command's other names (mitcad#1983) for a registered command.
// Each problem is logged; false when there is one.
bool checkLayoutCoverage(const CommandRegistry& registry);

class AutosaveManager;
class AutoselectPanel;
class QuickTodo; // view/QuickTodo.hpp: Add To-do's quick entry (mitcad#8137)
struct QuickTodoRoom; // view/QuickTodo.hpp: where its line may stand
class NotebookSearch; // notebook/NotebookSearch.hpp (mitcad#8137)
class PagePanel;      // notebook/PagePanel.hpp
struct PageLine;      // notebook/PageText.hpp
struct PageLink;
struct PageShown;
struct CommentShown; // view/Comments.hpp
class BusyMark; // framework/BusyMark.hpp: the selection card's (mitcad#4944)
class LibraryTextures; // mitcad#4092
class ScopedTiming; // framework/Diagnostics.hpp
class BrowserController;
class FilamentChangeDialog;
class CommandRegistry;
class CommandSearch;
class ComputeProgress;
class F3dImport;
struct ManufacturingService; // files/ManufacturingServices.hpp (mitcad#2043)
class ImageCalibration;
struct PrintImport;
struct PrintAppearanceCard; // MainWindowPrintAppearance.cpp (mitcad#6169)
struct PrintAppearanceReport;
struct LibraryTextureSet;
struct PrintBedChoices;
struct MeshPlan;
struct JointHolderQuestion;
struct MeshInsertChoice;
struct DesignImportBatch;
struct ProjectRow; // projects/ProjectsTree.hpp
struct JobBatch; // MainWindowJobs.cpp: jobs behind one progress dialog (mitcad#5090)
struct SvgPlacement; // files/MainWindowSvgPlace.cpp: Insert SVG's placement panel (mitcad#5709)
struct SheetPartsSource; // files/MainWindowSheetParts.cpp: Insert Sheet Parts' panel (mitcad#5795)
class FloatingLayout;
class GlassCard;
class LockController;
class DesignActivity; // files/DesignActivity.hpp (mitcad#6378)
class CloudController;
class CloudLinkPanel;
namespace cloudlibrary {
struct LinkedComponent; // cloud/CloudLibraryData.hpp
}
namespace community {
struct Meta;
struct Publication;
} // namespace community
enum class InPlaceEnd; // files/LockController.hpp
struct KeptDockState;     // framework/DockState.hpp
struct PanelLayout;       // framework/PanelLayouts.hpp (mitcad#3634)
struct DesignPanelLayout; // framework/PanelLayouts.hpp
class MeasureHistoryView;
class MessageBand;
class MessageCenter;
class LinkWatcher;
class DesignFileWatch;
class OverwriteConsent; // files/DiskChange.hpp
struct RevertState;     // files/FileCommands.hpp (mitcad#6256)
class MessageHistory;
class PointerNotice; // framework/PointerNotice.hpp (mitcad#4510)
class PreferenceLinkButton; // framework/PreferenceLinks.hpp (mitcad#6453)
class ProjectIndicator;
class AccountIndicator;
class ProjectsPanel;
class RemoteController;
class LiveController;
class ModeBanner;
class NavigationBar;
class Ribbon;
class SelectionFilterPanel;
class SelectionCreatePanel;
class MakeBodyCard;
class TitleBar;
class UpdateController;
struct TrialCloud;
class ReportCenter;
class SectionWorker;
class SectionHatchBoxes; // framework/SectionPreview.hpp (mitcad#5023)
class ViewController;
class ViewPanes;
class SpaceMouseController;
struct SpaceMouseRates;
class RepeatKeyFilter;
class StartPage;
class PaintWatch; // whether the widgets over the view reach the screen (mitcad#2031)
class CamSimulateDialog;
class CamPlayerDock;
class FoldingDock;   // sheet/FoldingDock.hpp (mitcad#6759)
class ExportOnSaveWriter; // files/ExportOnSaveWriter.hpp (mitcad#7241)
struct ExportPlates;      // files/FileDialogs.hpp
struct SheetFolding; // sheet/MainWindowFolding.cpp (mitcad#6759)
class FlightDock; // simulate/FlightDock.hpp (mitcad#6077)
class DropPlayerDock; // simulate/DropPlayerDock.hpp (mitcad#7011)
class FormCageOverlay; // a Form's cage over the view (mitcad#1757)
class PlaneNormalMarkers; // a selected or hovered construction plane's normal (mitcad#6564)
class RenderWorkspace; // the Render tab's workspace (mitcad#2013)
class TutorialGuide;   // the in-app tutorials' guide step (mitcad#2012)
struct GuideStep;
struct GuideEntity;    // a guide step's exact entity (mitcad#3254)
class TutorialPage;   // the tutorial pane's page, of the browser component's module
#ifdef MITCAD_MACOS_NATIVE_UI
namespace mac {
class NativeMacWindow;
}
using NativeMacWindow = mac::NativeMacWindow;
class NativeCommandForm;
class NativeWidgetView;
#endif
struct BrowserNode;
enum class WebFileKind;
enum class WebImportResult; // a download's outcome (mitcad#2281)
class WebDownloadFolders;
struct BrowserComponentInfo;
struct JointHighlight;
struct FileVersion;
struct VersionComparisonAnswer; // files/VersionHistory.hpp
struct VersionReleaseResult; // Mark as Release's outcome (mitcad#3548)
struct VersionMilestoneResult; // a milestone's (mitcad#8118)
struct MountPart;
struct EditOptionsCard; // Edit Options as a tool card (mitcad#2778)
struct RecoverableSession;
struct FileContent; // files/Autosave.hpp
class ShortcutDialog;     // Keyboard Shortcuts (mitcad#7828)
class ToolbarPanelReveal; // the hidden toolbar panel's reveal (mitcad#2426)
class TimelineWindow;     // the Floating Timeline in a window of its own (mitcad#3663)

namespace sketch {
struct PreparedSketch; // a sketch read before its edit opens (mitcad#6364)
class SketchPalette;
class Sketch3dController; // 3D sketches (mitcad#1524)
class Sketch3dPalette;
class SketchItemList; // in the timeline's place while sketching (mitcad#1492)
class ShownDimensions; // a shown sketch's dimensions outside sketch mode (mitcad#1772)
}
namespace flex {
class FlexEditController; // a Flex item's handles in the view (mitcad#1713)
}
namespace gravity {
class GravityController; // gravity's marker and a Flex item let hang (mitcad#1713)
}
namespace mcp {
class AgentIndicator;
class ChatGate;
struct ConnectedAgent;
struct OutgoingAgent;
} // namespace mcp
namespace agent {
class ChatController;
class ChatPanel;
} // namespace agent

namespace drawings {
class DrawingWorkspace;
class DrawingSketchEditor;
class DrawingsPanel;
struct SelectionSubject;
} // namespace drawings
namespace symbols {
class SymbolBrowser;
class SymbolExportCard;
class SymbolSearch;
} // namespace symbols
namespace printing {
struct PrintPicture; // printing/PaperPrint.hpp
} // namespace printing
class VersionWatermark;
class HeldKeyWatch; // mitcad#4711

// The model is driven with JSON commands and queries (see
// core/model-api/src/reference/README.md); geometry comes as Shape handles.
// Commands are defined declaratively (app/COMMANDS.md) and run by
// CommandSession; sketch mode is SketchController's; the browser, the
// timeline and the parameters dialog are BrowserController's (U3). The
// window holds the document, the selection and the modes.
class MainWindow : public QMainWindow, public SketchHost, public DocumentHost {
  Q_OBJECT

public:
  // With demo set, starts with a dimensioned block instead of an empty part.
  explicit MainWindow(bool demo = false, QWidget* parent = nullptr, bool nativeUi = false);
  ~MainWindow() override;

  WindowManager* windowManager() const { return m_windowManager; }
  QString documentFilePath() const { return m_filePath; }
  // The name the window title shows for the design: its file's name, else
  // the name it was given (a version opened as a design of its own, an
  // import opened as a new design), else "Untitled" (mitcad#2456: the
  // document tab of a design without a file shows it).
  QString documentTitleName() const { return documentName(); }
  // A Community publication opened read-only (mitcad#2978,
  // cloud/MainWindowCommunityOpen.cpp): its document tab's title, "Hex key
  // holder (Community, read-only)"; "" for any other design.
  QString communityTabTitle() const;
  // Whether the design has unsaved changes (mitcad#2348: another window's
  // remote work asks before it takes newer versions of the project).
  bool hasUnsavedChanges() const { return hasOwnChanges(); }
  // The frontend pauses hidden document viewers without replacing them.
  void setDocumentVisible(bool visible);
  bool closeDocumentWindow();
  void minimizeDocumentWindow();
  bool restoreRecovered(RecoverableSession& session);

  // Presents the selected frontend; the Qt host is the embedded viewport
  // root when AppKit owns the visible window.
  void present();
  // Its top-level window was shown for the first time: by present(), or by
  // the document frame that shows it (DocumentFrame's presenter). Whether
  // its widgets reach the screen (PaintWatch, mitcad#2031, mitcad#3502) and,
  // on Windows, what the screen shows (platform/PresentDiagnostics.hpp,
  // mitcad#2874).
  void noteWindowShown();
  bool usesNativeUi() const { return m_nativeUi; }
  // Logs the window's size and where its bars, docks and central widget
  // are ("Window layout: ..."), which every UI test's clicks and
  // screenshots depend on (tools/ui-layout.sh, mitcad#412).
  void logLayout() const;
  // The Docked layout's docks kept between starts (mitcad#2070, GitHub
  // mitcad/Mitcad#451, framework/DockState.hpp, MainWindowDocks.cpp);
  // nothing in the Floating layout or the AppKit frontend. Saved at quit
  // and when the last window closes (WindowManager), with the docks the
  // Start page or the Render workspace hid kept as shown, and beside it the
  // same arrangement as Export Settings carries it (dockLayout/,
  // mitcad#3258); logs "Dock state saved: ...". Not while an imported
  // arrangement waits for the next start ("Dock state not saved: ...").
  void saveDockArrangement();
  // Once the window's docks exist, before it shows: the first window of a
  // start (`first`) takes the arrangement kept at the last quit, its
  // floating docks at their kept frames where these are wholly on their
  // connected screens; another window the arrangement of the window it
  // opens from (`from`) as it shows it (docksShownOutside: also the
  // floating docks its tab hid), its floating docks at the same frames
  // where these are wholly on their connected screens (mitcad#3900). Logs "Dock state
  // restored: ..." (", <dock> docked: screen gone"), "Dock state ignored:
  // ..." or "Dock state: none saved, ...". After Import Settings brought
  // the Docked panels' arrangement (mitcad#3258), the first window takes
  // that one instead, once: "Dock state imported: ...".
  void restoreDockArrangement(bool first, MainWindow* from);
  // Restore Default Layout: the docks as the window made them, at once.
  void restoreDefaultDocks();
  // Restore Default Layout for the Timeline (mitcad#3663,
  // browser/MainWindowTimelinePanel.cpp): its settings forgotten once
  // (shown, at the bottom), then each window's Timeline back in the window
  // (Floating; Docked: restoreDefaultDocks docks it) and shown. Logs
  // "Timeline restored to the default layout".
  static void forgetTimelinePanelSettings();
  void restoreDefaultTimeline();
  // Export Settings (mitcad#3258, framework/DockLayoutTransfer.hpp): the
  // Docked panels' arrangement of this window as it is now kept for the
  // file (dockLayout/). Nothing in the Floating layout (the file then
  // carries the one kept at the last quit in the Docked layout) or while an
  // imported one waits for the next start.
  void keepDockLayoutForExport();

  // Panel layouts and design tags (mitcad#3634, GitHub mitcad/Mitcad#1232,
  // MainWindowPanelLayouts.cpp, framework/PanelLayouts.hpp,
  // framework/DesignTags.hpp; app/COMMANDS.md "Panel layouts and design
  // tags"). Nothing of it in the Floating layout or the AppKit frontend.
  //
  // A new window's docks (WindowManager::createWindow): the default panel
  // layout where one is chosen, its floating docks at their captured frames
  // where these are wholly on connected screens, in every window ("Panel
  // layout '<name>' restored: ..."); false (nothing done) with no default,
  // or in the first window of a start while an imported arrangement waits
  // (restoreDockArrangement then does as before).
  bool applyDefaultPanelLayout(bool first);
  // The arrangement of this window's docks as Preferences › Display ›
  // Panel layouts captures it (invalid where the window keeps none), and a
  // captured one given to this window's docks now, also over the Start
  // page, the Render workspace or a drawing, which keep the docks they
  // hide. False where it did not restore ("... ignored: ...").
  DesignPanelLayout capturePanelLayout();
  bool applyPanelLayout(const PanelLayout& layout);
  // The design's tag (framework/DesignTags.hpp): its index among the
  // DesignTag colors, given by WindowManager, and its override (Tab Color;
  // an invalid color for none, saved for a saved design). The dot's color
  // on `palette`; "teal", "custom #rrggbb" for the logs.
  int designTag() const { return m_designTag; }
  void setDesignTag(int tag);
  QColor designTagOverride() const { return m_designTagOverride; }
  void setDesignTagOverride(const QColor& color);
  QColor designDotColor(const QPalette& palette) const;
  QString designDotDescription() const;
  // The design's name as its tab shows it (no file extension), for the
  // floating panels' title rows.
  QString designCueName() const;
  // A command's keys as its action has them now (mitcad#4515: the document
  // frame takes the keys of Open Designs…, Next and Previous Design, Next
  // and Previous Tab itself): none when removed, or disabled by a
  // conflict. Read from the action, not the settings, at every key.
  QList<QKeySequence> installedCommandKeys(const QString& id) const;
  // The design's name, tag and override on its docks (PanelTitleBar
  // paints the dot and the name on a floating system-framed panel), the
  // frameless floating docks' titles, and the design's tab; logs "Design cue:
  // 'Bracket' teal; floating: browserDock" when it changed.
  void updateDesignCue();
  // A saved design's own arrangement as it closes (another design in the
  // window, its window closed, the last design closed to the Start page):
  // kept where it differs from the default panel layout's, forgotten where
  // it is the default's; nothing with no default. Its tab color kept too.
  void rememberDesignPanelLayout();
  // A saved design's Browser row folds and timeline group folds as it
  // leaves the window (as above, and saved under another name), kept on
  // this computer for its next opening (mitcad#6572, browser/DesignFolds.hpp;
  // browser/MainWindowDesignFolds.cpp).
  void rememberDesignFolds();
  // Floating docks of separate design windows on one another
  // (WindowManager::setActiveWindow): the active design's shown floating
  // docks' frames; another window hides its floating docks that lie under
  // one of them ("Floating panels covered: ...") and shows those that no
  // longer do; the active one shows its covered ones and raises its
  // floating docks ("Floating panels uncovered: ...").
  QList<QRect> shownFloatingPanelFrames() const;
  void coverFloatingPanels(const QList<QRect>& frames);
  void uncoverFloatingPanels();

  // Settle the camera and refresh the active input's diagnostic pick places.
  // False only while the places cannot be read yet; true when they were
  // logged again or the ones logged last stand (no active pick input, or
  // picking suspended by a job).
  bool refreshLoggedPickPlaces();
  // "Sketch entity <sketch>/<id> at x,y" for UI tests (MITCAD_LOG_PICKS),
  // while a command's input takes sketch curves or points: logged as the
  // input becomes the active one, and again by a test step that moves the
  // camera under it (view-frame-box, mitcad#6351).
  void logSketchEntityPlaces();
  // Settle the camera (a fit can wait for the next paint) and log the
  // bodies' and the sketch entities' places again where it moved them, for
  // a UI test's click at one (mitcad#7356).
  void refreshLoggedViewPlaces();
  // For UI tests (MITCAD_LOG_PICKS): where a click with no command picks
  // each face, edge and vertex the selection filters take, logged as a
  // command's input logs them (mitcad#1955: a surface body's free edges);
  // a later click-pick refreshes them. False while they cannot be read yet,
  // or outside the idle selection.
  bool logIdlePickPlaces();
  // The window's own menu of its panels, which a right-click on a dock's
  // title, the Docked toolbar or the space between them opens (Qt's): the
  // docks' entries only, never the ribbon's toolbar (mitcad#1451), logged
  // as "Window context menu: Browser | Timeline | ...".
  QMenu* createPopupMenu() override;

  OcctViewer* viewerWidget() const { return m_viewer; }
  // The 3D mouse (mitcad#951): the test driver injects its input here.
  SpaceMouseController* spaceMouse() const { return m_spaceMouse; }
  DocumentSession& documentSession() const { return *m_documentSession; }

  // Live MCP access runs on the UI thread and follows the same model and
  // edit-lock workflows as this window. A replacement invalidates its ID.
  QString mcpDocumentId() const { return m_mcpDocumentId; }
  QJsonObject mcpDocumentInfo() const;
  // What MCP and the chat may disclose of this design's AI assistant
  // content (mitcad#5776, agent/MainWindowAgentContent.cpp): its sources,
  // the project's and the design's instructions and the user's approvals,
  // as LiveMcpSession::set_mcp_disclosure takes it.
  QJsonObject agentDisclosure();
  // The design's comments as an assistant may read them now (the chat's
  // attached comments, checked when a message is sent).
  QJsonObject agentComments();
  // The long analyses (mitcad#2540, mitcad_mcp::query_jobs) run as a model
  // job with the progress and its Cancel; the others are read inline.
  QJsonObject mcpQuery(const QJsonObject& request);
  // model_command's arguments: a command or an array of them, and how much
  // of the document the result holds (mitcad#689).
  QJsonObject mcpCommand(const QJsonObject& arguments);
  // One call of the live catalog's tools on this window and its document
  // (mitcad#265; MainWindowMcp.cpp, MainWindowMcpUi.cpp): document_list,
  // model_query, model_command, document_save and the ui_* tools. Throws
  // mcp::Refusal (busy, with when to retry) or another std::exception with
  // the reason when it is refused.
  QJsonObject mcpTool(const QString& name, const QJsonObject& arguments);
  QJsonObject runMcpTool(const QString& name, const QJsonObject& arguments); // mcpTool's own part
  // The MCP connection whose call runs now (the live server sets it around
  // mcpTool, mitcad#3224): ui_camera's poses are that connection's, and the
  // camera resource names it as what moved the camera.
  void setMcpCaller(const QString& connection) { m_mcpCaller = connection; }
  // Live MCP's camera resource mitcad://camera (mitcad#3224,
  // MainWindowMcpNavigation.cpp): this view's camera with its revision,
  // what moved it last (`cause`, and `connection`: the MCP connection's id
  // when one did; the live server tells each client whether it was its
  // own) and whether a stream of poses runs.
  QJsonObject mcpCameraResource() const;
  // Live MCP's working context mitcad://ui-context (mitcad#4989,
  // MainWindowMcpUi.cpp), for controllers whose buttons follow it: this
  // design's handle, its workspace, the toolbar tab shown by its layout
  // name and whether a 2D or 3D sketch is being edited; no design content.
  QJsonObject mcpUiContext() const;
  // The toolbar: the live server hears of its tab and its sketch mode
  // changing (mitcad#4989).
  Ribbon* ribbon() const { return m_ribbon; }
  // The in-app tutorials' guide step in this window (mitcad#2012,
  // tutorials/TutorialGuide.hpp), made on first use: a tutorial page's
  // bridge and live MCP's ui_guide show it, its state is the resource
  // mitcad://ui-guide.
  TutorialGuide* guide();
  // The agents connected through MCP (initialized sessions): the agent
  // indicator (mitcad#710) names them and its menu disconnects them all,
  // Connect AI Assistant those of the assistant chosen (mitcad#706), through
  // `disconnect` with their ids (ConnectedAgent::id).
  void setMcpAgents(const QList<mcp::ConnectedAgent>& agents, std::function<void(const QStringList& ids)> disconnect);
  // The assistants the listener let go while idle that have not come back
  // (mitcad#6605), by their clients' names: they connect again by themselves.
  void setMcpReleased(const QStringList& names);
  // The live MCP listener started (its instance id and port), or did not
  // and why: the agent indicator says so.
  void setMcpListener(const QString& instance, int port);
  void setMcpUnavailable(const QString& reason);
  const QStringList& mcpAgentNames() const { return m_mcpAgentNames; }
  // The chat panel's approvals of its own agent's calls (mitcad#947,
  // agent/MainWindowChat.cpp); null without the panel.
  mcp::ChatGate* chatGate() const;

  // Sets a parameter's value (mm or rad, written in its unit), as typed in
  // the parameters dialog (--set).
  bool setParameterValue(const QString& name, double value);

  // Replaces the document with a file without asking about unsaved
  // changes: a design, or any file Import takes as a new document (an
  // .f3d design is imported with its history after the window shows;
  // U6). On failure, returns false with the reason in error; when the
  // user cancelled opening a design, error is empty.
  bool openFile(const QString& path, QString& error);

  // Opens a file the system asks for (Finder, the Dock, `open -a`) the way
  // File > Open does, after asking about unsaved changes, and brings the
  // window to the front.
  void openExternalFile(const QString& path);

  // A MitCad link (mitcad#2403, cloud/MainWindowCloudLinks.cpp) from
  // `source` (LinkReceiver::sourceName): read by the core's strict parser,
  // weighed by the policy (MitCad Cloud on, Preferences › Links), asked
  // about once, then opened from the window's own configured service.
  void openLink(const QString& link, const QString& source);

  // Whether MitCad Cloud links reach this MitCad (mitcad#2450,
  // cloud/MainWindowLinkScheme.cpp, cloud/LinkScheme.hpp): asked once at
  // start, when the window shows and no dialog is open, while MitCad Cloud
  // is on and the links open another MitCad or nothing; Register makes this
  // MitCad their handler, a failure said in the status bar.
  void askLinkSchemeAtStart();

  // Offers the unsaved work that sessions which did not end normally left
  // in the recovery folder (P8c), if there is any; an .f3d design opened at
  // start-up comes in first.
  void recoverAtStart();

  // Point data files that no design needs (mitcad#3434;
  // MainWindowPointClouds.cpp): the point data folder swept of the files of
  // full imports closed without saving and of orphans, keeping those an
  // autosaved design of the recovery folder names. In the background, or
  // at once with `wait` (the application's end). Logs `Point data swept: 2
  // file(s), 3.5 MB removed` when it removed any.
  static void sweepPointData(bool wait);

  // The Start tab when MitCad starts (mitcad#1258; MainWindowStart.cpp):
  // shown with no design open unless `skip` gives a reason to bypass it
  // (a file opens, a test's run). Logs "Start page at launch: shown" or
  // "Start page at launch: off (<why>)". main() calls this before showing
  // the window. Recovery and the Start action run afterwards.
  void showStartPageAtLaunch(const QString& skip);
  // The Start action (mitcad#3546, files/StartAction.hpp), once, after the
  // recovery question: only when showStartPageAtLaunch showed the page and
  // the page still shows; `before` non-empty (a link or a file the system
  // opens) and recovery offered come first. Runs the Start page's New
  // Design, opens the last native design as File › Open Recent does, or
  // Open…'s system file dialog; the page stays when that cannot be done.
  // Logs "Start action: <id>" or "Start action: <id> not run (<why>)".
  void runStartActionAtLaunch(const QString& before);
  // The Start page left for the design (a click on its document tab in the
  // top bar's title row, mitcad#1990, both layouts on Windows and Linux,
  // mitcad#2082, or in the macOS Docked designs' tab row): Design's tab
  // shown last; nothing while the page is not shown. Logs "Start page left
  // by <by>": "the design's tab", or "an open of the design" when a Recent
  // designs card, File › Open Recent or Open… asks for a design this window
  // has open already (WindowManager::openFile, mitcad#3821).
  void leaveStartPageForDesign(const QString& by = QStringLiteral("the design's tab"));
  // The Docked toolbar as the Start page has it (mitcad#2082). With the top
  // bar of Windows and Linux (createDockedTopBar) the title row stays and
  // the toolbar panel under it is hidden over the page, as the Floating
  // layout hides it: "Docked toolbar panel hidden (Start)", "Docked toolbar
  // panel shown". In the macOS Docked toolbar (no Home): over the page
  // hidden whole while the window's frame shows the designs' tabs (two
  // designs or more: the shown design's tab leads back), else its tab row
  // alone (Ribbon::setTabRowOnly); off the page whole again. Logs "Docked
  // toolbar on the Start page: hidden (the designs' tabs lead back)",
  // "Docked toolbar on the Start page: tab row only" and "Docked toolbar
  // back: workspace block, tab row and groups". The document frame calls it
  // as its tabs show or hide; nothing in the Floating layout.
  void updateStartToolbar();
  // What became of a request for the Start page with something on it:
  // shown; Unavailable in this window (the caller's other way, or its
  // message); DrawingKept, the user keeps editing the open drawing's title
  // block (leaveDrawing, mitcad#6417), so that what asked for the page ends
  // there without another word.
  enum class StartRequest { Shown, Unavailable, DrawingKept };
  // The Start page with a group's add card (mitcad#2336): "projects" for
  // File › New Project…, "public" for New Project in MitCad Cloud…;
  // Unavailable when the window has no Start tab or the group is not shown
  // (the caller then opens its dialog). Logs "Start page add card: …".
  StartRequest showStartAddCard(const QString& groupKey);
  // The Start page's Community with its gallery (mitcad#2978): Open
  // Project…'s Browse Community… (`from` for the log). Unavailable when the
  // window has no Start tab or the Community row is not there.
  StartRequest showStartCommunity(const QString& from);
  // The Start page with a project's designs (Open Project…, mitcad#5750):
  // the project of `root` and its folder `folder` (relative, "" its top),
  // that project read first. Unavailable when the window has no Start tab.
  StartRequest showStartProject(const QString& root, const QString& folder);
  // Publish Design to MitCad Cloud… (mitcad#2480): the Start page with My
  // public projects' add card in its publish form for the saved design
  // file `design` (shown once the cloud groups are read); after Publish or
  // Cancel the window goes back to its design, whose band says where the
  // copy went. Unavailable when the window has no Start tab or MitCad Cloud
  // has no account. `untitled`: `design` is the window's untitled design
  // staged for it (stageUntitledDesign): once its project is made the window
  // saves it there (savePublishedCopy), and the staged folder goes. `from`: Save
  // As › MitCad Cloud of the saved design at `from` (mitcad#2628), saved
  // there the same way while the window still shows it.
  StartRequest showStartPublishCard(const QString& design, bool untitled = false, const QString& from = QString());
  // Move Project to MitCad Cloud… (mitcad#2486): the Start page with My
  // public projects' add card in its move form for the local project at
  // `root` (shown once the cloud groups are read; its unsaved changes asked
  // about by the caller first). Cancel takes the window back to its design;
  // Move opens the moved project's working copy, whose band says where it
  // went (a project per folder: the status bar says so). Unavailable when
  // the window has no Start tab or MitCad Cloud has no account.
  StartRequest showStartMoveCard(const QString& root);
  // A cloud project's Remove from This Computer (mitcad#2336): its working
  // copy's folder removed after one question (saves that wait named), not
  // while it is the window's project. Logs "Start page removed the working
  // copy of <name>".
  void removeCloudWorkingCopy(const QString& root, const QString& name);
  // The last design closed with Preferences › General › Quit MitCad when
  // the last design is closed off (mitcad#2142; WindowManager::closeDesign):
  // after the save question the design goes, and the window stays on the
  // Start page with no design open ("Last design closed: Start page"). An
  // empty untitled design waits under the page, but no tab, title or
  // Window menu entry names it; New, Open, a save of it (Save As) or leaving
  // the page (a command of the view) start from it. False when the save
  // question is cancelled or the close waits for a running command.
  bool closeToStartPage();
  // Whether the window holds a design: false between closeToStartPage and
  // the next design (New, Open, the Start page left).
  bool hasDesign() const { return !m_noDesign; }

  // Fetches the library sources with Auto-update in the background, one
  // after another, without a dialog (mitcad#576; MainWindowLibraries.cpp):
  // the status bar says what is new. Called once by main() after the window
  // shows, never in the CLI, the MCP server or a UI test script's run.
  void updateLibrariesAtStart();

  // A job computes the model on the worker thread (P7); the document is
  // the worker's until it is done. (CommandHost and DocumentHost.) The
  // selection card's reads (mitcad#4944) are not counted: they give way to
  // any use of the document (DocumentSession::readsGiveWay), so a command,
  // a menu or a key right after a pick is not refused; while they stop for
  // another caller they are counted (holdsModel). Code that touches
  // the document itself checks DocumentSession::busy and gives way. Busy
  // too while a long step on the UI thread lets the event loop turn (an
  // open showing its design, mitcad#5372, BusyTurns.hpp): what a timer
  // would start then waits for the step's end.
  bool modelBusy() const override { return m_documentSession->holdsModel() || BusyTurns::turning(); }
  // As idleDocument decides it, without stopping what gives way (both
  // hosts', mitcad#6114).
  bool modelHeld() const override { return m_documentSession->refusesReads() || BusyTurns::turning(); }
  QString modelJobName() const override {
    return BusyTurns::turning() ? QStringLiteral("a long step's turn of the event loop")
                                : m_documentSession->jobLabel();
  }
  // No job holds the document now: the selection card's reads, which
  // modelBusy does not count, have given way.
  bool documentFreeNow() const;
  void whenIdle(QObject* context, std::function<void()> call) override;
  bool modelReadsWithoutWaiting() const override { return !m_documentSession->busy(); }
  std::shared_ptr<void> shareReads(const QString& what) override;
  bool lastCancelled() const override { return m_lastCancelled; }
  bool asynchronousPreviews() const override { return true; }
  bool modelPreviewAsync(const QByteArray& request, const QString& name, QObject* context,
                         AsyncCompletion completion) override;
  bool modelRuntimeCommandAsync(const QJsonObject& request, QObject* context, AsyncCompletion completion) override;
  bool yieldModelJob() override { return m_documentSession->yieldRuntimeJob(); }
  bool idleCallsWaiting() const override { return m_documentSession->idleCallsWaiting(); }
  void cancelModelJob() override { m_documentSession->cancelJob(); }
  void testStep(const QString& step) override { m_documentSession->testStep(step); }
#ifdef MITCAD_MACOS_NATIVE_UI
  bool asynchronousCommands() const override { return m_nativeUi; }
  bool modelCommandAsync(const QJsonObject& request, QObject* context, AsyncCompletion completion) override;
  bool modelInspectionAsync(const QString& name, QObject* context, InspectionTask task,
                            InspectionCompletion completion) override;
#endif

  // CommandHost
  QJsonValue query(const QJsonObject& query) const override;
  // Off the UI thread, then the running command's inputs shown again
  // (mitcad#7226; files/MainWindowPrint.cpp).
  void readAside(const QJsonObject& request, std::function<void(const QJsonValue& answer)> done) const override;
  // With the model's own text (mitcad#6624): the snapshot's reads, which no
  // answer kept for a refresh or for updateActions stands for, except the
  // profiles' (DocumentSession::profilesRead).
  QueryAnswer queryAnswer(const QJsonObject& request) const override;
  // Measure over a command set aside (MainWindowOverCommand.cpp).
  bool commandSetAside() const override { return !m_overSession.isNull(); }
  // As query(), but a query the model refuses (a body, sketch or feature
  // that is no longer there, a stale uid) answers {"error": {"message"}}
  // with the model's words instead of throwing rust::Error (mitcad#4144):
  // for a caller with nothing to catch the refusal, such as the UI test
  // driver's model steps, where an escaped refusal ended the app.
  QJsonValue queryOrError(const QJsonObject& query) const;
  QString lengthUnit() const override; // mitcad#888
  LengthFormat lengthFormat() const override; // mitcad#3252
  QJsonObject documentUnits() const override; // mitcad#3401, mitcad#3618
  std::shared_ptr<geometry::Shape> bodyShape(const QString& uid) const override;
  OcctViewer& viewer() override { return *m_viewer; }
  QJsonObject modelCommand(const QJsonObject& request) override { return command(request); }
  QJsonObject modelPreview(const QByteArray& command, const QString& name) override;
  // An edit's first preview in the final tier (mitcad#5492).
  QJsonObject modelFinalPreview(const QByteArray& command, const QString& name) override;
  bool modelFinalPreviewAsync(const QByteArray& request, const QString& name, QObject* context,
                              AsyncCompletion completion) override;
  void clearModelPreview() override;
  std::shared_ptr<geometry::Shape> previewBodyShape(const std::string& uid) const override;
  std::shared_ptr<geometry::Shape> previewToolShape() const override;
  std::shared_ptr<geometry::Shape> previewRemovedShape(std::size_t index) const override;
  bool refinePreviewDisplay(const std::vector<std::shared_ptr<geometry::Shape>>& bodies, QObject* context,
                            std::function<void(bool)> done) override;
  bool runCommand(const QJsonObject& command, QJsonObject* result = nullptr) override;
  bool runCommandStep(const QJsonObject& command, QJsonObject* result = nullptr) override;
  bool runCommands(const QJsonArray& commands, const QString& label) override;
  bool runCommandsAnswered(const QJsonArray& commands, const QString& label, QJsonObject& last) override;
  void refreshScene() override;
  void inputActivated(SelectFilter filter) override;
  void setConstructionHidden(bool hidden) override;
  void setOccurrencesHidden(const QStringList& occurrences) override;
  void showMotionPose(const QJsonArray& placements) override; // MainWindowMotion.cpp (mitcad#7238)
  void showHint(const QString& message) override;
  // A warning on the status line: the warning colour (mitcad#655); a
  // command's too (CommandHost, mitcad#5983).
  void showWarning(const QString& message) override;
  // A message about no feature that names its places itself (mitcad#3273:
  // a CAM operation's refusal, the point where the tool would first cut
  // into the part): the status line and the message band paint them while
  // the pointer is over it, as a feature's message paints its notices'.
  void showPlacedStatus(const QString& message, NoticeLevel level, const QJsonArray& places) override;
  // A message with details behind it (mitcad#4397: a send's line with the
  // count of its warnings): the message band and the status line show the
  // message, its row in the message history opens the details.
  void showDetailedStatus(const QString& message, NoticeLevel level, const MessageDetails& details) override;
  // A message about files (mitcad#7827, DocumentHost::showFileStatus): its
  // menu copies their paths (MessageEntry::files).
  void showFileStatus(const QString& message, NoticeLevel level, const QStringList& files,
                      const QJsonArray& places = QJsonArray()) override;
  // An error about a command not sent, put right by its success
  // (mitcad#5381, DocumentHost::showSubjectStatus).
  void showSubjectStatus(const QString& message, NoticeLevel level, const QString& subject) override;
  TopoDS_Shape itemShape(const SelectionItem& item) const override;
  std::shared_ptr<void> itemShapeBatch() const override; // mitcad#679
  TopoDS_Shape analysisShape(const QJsonObject& request) const override;
  double pixelSize(const gp_Pnt& point) const override; // mitcad#417
  Qt::KeyboardModifiers pointerModifiers() const override; // mitcad#1713
  std::optional<gp_Dir> towardViewer(const gp_Pnt& point) const override; // mitcad#525
  std::optional<double> editClickDistance(const gp_Pnt& point) const override; // mitcad#4637
  QStringList bodyUids() const override;
  std::vector<BodyDisplay> modelBodies() const override;
  void showSection(const QJsonValue& plane) override;
  // A plane dragged by Section Analysis' handle (mitcad#3662,
  // MainWindowSection.cpp).
  void showDraggedSection(const QJsonValue& plane) override;
  // The handle of that drag let go (mitcad#5028, MainWindowSection.cpp).
  void endSectionDrag() override;
  void keepDraggedSection() override;
  QJsonValue section() const override { return m_section; }
  // A feature preview cut at the view's plane (mitcad#943;
  // MainWindowSection.cpp).
  QJsonValue sectionCutPlane() const override;
  std::shared_ptr<PreviewSection> sectionPreview(const std::vector<PreviewClipTarget>& targets, QObject* context,
                                                 std::function<void()> ready) override;
  void showSectionCapsOf(const std::vector<BodyDisplay>& bodies, bool preview) override;
  // Print Analysis (mitcad#620; MainWindowPrintAnalysis.cpp): the panel's
  // overlay, and its long queries as model jobs.
  void showPrintAnalysis(const QJsonObject& overlay) override;
  QJsonObject jobQuery(const QJsonObject& query, const QString& stage) override;
  // After the view shows the section's clipped bodies, off the UI thread
  // (MainWindowSection.cpp, mitcad#438).
  void measureLater(const QJsonObject& query, QObject* context, Measured done) override;
  // Measure's history (mitcad#648; MainWindowMeasureHistory.cpp).
  void inspectionRecorded(const CommandDef& def, const CommandState& state, const Inspection& result) override;
  void editInstead(const QString& uid, const QString& input) override;
  QString profileOccurrence(const QString& sketch) const override { return placingOccurrence(sketch); }
  QString editedSketch() const override; // mitcad#869
  QSet<QString> editedSketchItems() const override; // mitcad#6690
  bool editedSketchHas(const QString& id) const override; // mitcad#6690
  QString bodyOccurrence(const QString& body) const override;
  QString datumOccurrence(const QString& datum) const override;
  gp_Trsf datumPlacement(const QString& datum) const override; // mitcad#1029
  const SelectionScope* commandScope() const override; // mitcad#217
  // Parameter names picked from the view (mitcad#250;
  // MainWindowParameterPicks.cpp).
  std::vector<ShownSketch> shownSketches() const override;
  // The Construct commands' question whether to activate the picked
  // geometry's component (mitcad#960), and a feature that changes the
  // picked body activating its component (mitcad#1634; MainWindowActivate.cpp).
  void pickComing(const CommandDef& def, const InputDef& input, const SelectionItem& item) override;
  QString originRefusal(const SelectionItem& item, bool takesOtherOrigins) const override; // mitcad#3322, #6000
  QString originDrawnAt() const override; // mitcad#6000
  // The panel's Activate button for picks of several components
  // (mitcad#1634, browser/ActivateOnPick.hpp).
  QJsonObject activationOffer(const CommandSession& session) const override;
  void takeActivationOffer(CommandSession& session) override;

  // SketchHost
  const Selection& selection() const override { return m_selection; }
  void setSelection(const Selection& items) override;
  // Clears the selection and the timeline's with it (Esc, Clear Selection;
  // mitcad#961): a feature selected on the timeline alone, as a failed one
  // is, has nothing in the selection that would clear it.
  void clearSelection();
  void pick(const Selection& items, Qt::KeyboardModifiers modifiers) override;
  void showError(const QString& message) override;
  // An error of a source that lasts while it is open, and that source
  // closing (mitcad#1621): the Docked status line and the message band
  // lose its error; logged `Status error source: <source>` and `Status line
  // cleared (<source> closed)`.
  void showSourceError(const QString& message, const QString& source) override;
  void showSourceAction(const QString& message, NoticeLevel level, const QString& source, const QString& action,
                        const QString& tooltip, std::function<void()> run) override;
  void closeMessageSource(const QString& source) override;
  bool sketchClickable(const SelectionItem& item, bool expanded) const override; // mitcad#217
  bool sketchAxesPickable() const override;                                      // mitcad#876
  QStringList sketchAxisPicks() const override;                                  // mitcad#876
  bool sketchSnapsPickable() const override;                                     // mitcad#1563
  QStringList sketchSnapPicks() const override;                                  // mitcad#1563
  bool sketchDimensionsPickable() const override;                                // mitcad#3525
  bool sketchDimensionsInsertable() const override;                              // mitcad#5999
  bool insertSketchDimension(const QString& dimension, const QString& parameter) override; // mitcad#5999
  bool sketchItemPreviewed(const QString& id) const override;                    // mitcad#6690
  void refusePreviewedDimension(const QString& dimension) override;              // mitcad#6714
  std::optional<SketchHandle> sketchHandle() const override;                     // mitcad#1563
  void dragSketchHandle(const SketchHandle& handle, double x, double y) override; // mitcad#1563
  bool sketchPointerTaken() const override;                                      // mitcad#2674
  SketchPointerAnswer sketchPointerEvent(const SketchPointerEvent& event) override; // mitcad#2674
  std::vector<SketchGuide> sketchGuides() const override;                        // mitcad#2674
  void deliverPendingPicks() override;                                           // mitcad#488
  quint64 settleClicks() override;                                               // mitcad#7012
  bool picksWaiting() const override;                                            // mitcad#7012
  bool openToolPanel(const QString& id, std::function<void(bool committed)> finished) override; // mitcad#6990
  void setToolPanelInput(const QString& input, const QString& text) override;    // mitcad#6990

  // DocumentHost (the browser, the timeline and the parameters dialog)
  const CommandContext& model() const override { return *this; }
  bool runModelCommand(const QJsonObject& command, QJsonObject* result = nullptr) override;
  bool runModelCommands(const QJsonArray& commands, const QString& label) override;
  bool runModelCommandsAnswered(const QJsonArray& commands, const QString& label, QJsonObject& last) override;
  int refusedCommand() const override { return m_refusedCommand; } // mitcad#7004
  std::shared_ptr<ModeledThreadsPreview> modeledThreadsPreview() override; // mitcad#7715
  bool runNamedModelCommands(const QJsonArray& commands, const QString& label) override;
  bool runModelCommandsTelling(const QJsonArray& commands, const QString& label, bool named,
                               const std::function<QString(int)>& lead) override; // mitcad#7409
  // Refused ones left out, the rest one step (mitcad#5471; MainWindowDrawings.cpp).
  bool runEachModelCommand(const QJsonArray& commands, const QString& label, QList<int>* refused) override;
  void beforeCountedSteps() override; // MainWindowDrawingSketch.cpp
  // Both: `nameSingle` names a single undo step `label` too (mitcad#1287);
  // `last` takes the answer to the last command (mitcad#7113); `lead` says
  // what stands before a refusal's reason (runModelCommandsTelling).
  bool runModelCommandSteps(const QJsonArray& commands, const QString& label, bool nameSingle,
                            QJsonObject* last = nullptr, const std::function<QString(int)>& lead = {});
  // A dialog's preview, and its OK (mitcad#3715).
  bool runPreviewCommand(const QJsonObject& command, QJsonObject* result = nullptr) override;
  void commandApplied(const QJsonObject& command) override;
  QString lastError() const override { return m_lastError; }
  bool canChangeModel(bool visibilityOnly = false) const override;
  QString changeBlockedReason() const override;
  QString readOnlyReason() const override;
  bool designReadOnly() const override { return windowReadOnly(); } // mitcad#3617
  // The live MCP document id, new with every design (mitcad#452).
  QString designId() const override { return m_mcpDocumentId; }
  // Its file, for Edit Parameters' grouping per design (mitcad#3255).
  QString designFile() const override { return m_filePath; }
  // How long it has been open and worked on (mitcad#6378).
  DesignTimes designTimes() const override;
  void showStatus(const QString& message, NoticeLevel level) override;
  void showLinkedStatus(const QString& message, const QString& component) override; // files/MainWindowLinks.cpp
  // Says once that the default material for new designs was not found
  // (mitcad#6570, takeNewDesignMaterialNotice), in this window when it
  // shows.
  void showNewDesignMaterialNotice();
  // A sketch's notice (mitcad#4535, SketchHost::showNotice): shown in the
  // message band also while hints are kept out of it.
  void showNotice(const QString& message, NoticeLevel level) override;
  // A message about a feature (mitcad#1042): its history row selects it.
  void showFeatureStatus(const QString& message, NoticeLevel level, const QString& feature) override;
  void editFeature(const QString& uid) override;
  void editFeatureThen(const QString& uid, std::function<void(bool committed)> finished) override;
  void startCommand(const QString& id, const Selection& preselection,
                    std::function<void(bool committed)> finished) override;
  bool offersCommand(const QString& id, const Selection& items) const override;
  void createSketchOn(const SelectionItem& plane) override;
  void pickItems(const Selection& items) override;
  // Mount Component's library and web sources (mitcad#4374,
  // webbrowser/MainWindowComponentWeb.cpp).
  QString insertLibraryCopyForMount() override;
  void openComponentWebForMount() override;
  void endMountIsolation() override;
  void showForMount(const QString& occurrence, const std::function<TopoDS_Shape()>& bodies) override;
  void endMountView() override;
  bool takesFeatures() const override;
  bool takesFeature(const SelectionItem& item) const override;
  void lookAt(const SelectionItem& item) override;
  void showNamedView(const QString& view) override;
  void saveNamedView(const QString& name, bool replace) override;
  // Edit Named View… (mitcad#5476): the named view in its panel.
  void editNamedView(const QString& name) override;
  void exportSketch(const QString& sketch) override;
  // Convert to 3D Sketch from the Browser (mitcad#1544,
  // MainWindowSketch3d.cpp): the planar sketch opened, then converted.
  void convertSketchTo3d(const QString& sketch) override;
  // Convert to 2D Sketch from the Browser (mitcad#1550): the 3D sketch
  // opened, then turned back into 2D.
  void convertSketchTo2d(const QString& sketch) override;
  // A sketch command from the Browser's and the Timeline's menus
  // (mitcad#4799): the sketch opened, then the command started in it.
  void startSketchCommand(const QString& sketch, const QString& id) override;
  void editAnalysis(const QString& name) override;
  void animateJoint(const QString& uid, const QString& occurrence) override;
  void animatePanelMotion(const PanelMotion& motion) override; // mitcad#1790
  void previewJoint(const QString& uid, const QString& occurrence) override;
  void previewBodies(const QString& row, const QString& body, const QString& occurrence) override;
  void previewOccurrences(const QStringList& occurrences) override;
  // What a feature uses of another, drawn and framed for the Dependencies
  // window (mitcad#7005; MainWindowUsedGeometry.cpp).
  ShownGeometry showUsedGeometry(const QString& feature, const QJsonArray& geometry) override;
  ShownGeometry shownResult(const SelectionItem& item) override;
  QString frameShownGeometry() override;
  void previewDatum(const BrowserNode& node) override;
  // The places a notice names, painted while the pointer is over it
  // (mitcad#1327; MainWindowNoticeHover.cpp): from the command panel's
  // message (CommandHost), a feature's notices from the Browser's row, the
  // message band and the Docked status line (empty uid: left).
  void hoverNoticePlaces(const QString& source, const QJsonArray& places,
                         const std::vector<BodyDisplay>& preview) override;
  // With what a feature uses of another (mitcad#7005, showUsedGeometry).
  std::vector<HighlightDisplay> noticeHighlights() const override;
  // An inspection's Isolate (mitcad#5423, CommandHost::isolateFromCommand):
  // the Browser's Isolate on its items (MainWindowVisibility.cpp).
  bool isolateFromCommand(const Selection& items) override;
  void previewNoticePlaces(const QString& source, const QString& feature) override;
  // A sketch's Browser row under the pointer (mitcad#4947;
  // MainWindowBrowserHover.cpp): the sketch drawn as a notice place
  // of kind "sketch" with its notices' places, source "browser".
  void previewBrowserSketch(const BrowserNode& node) override;
  // The message band's or the status line's message under the pointer
  // (mitcad#3273): the places it names itself where it has any, else its
  // feature's (previewNoticePlaces); both empty: left.
  void hoverMessagePlaces(const QString& source, const QString& feature, const QJsonArray& places);
  // A sketch command's blocking constraints, painted in the edited sketch
  // (mitcad#1566; MainWindowNoticeHover.cpp).
  void sketchConflict(const QStringList& items, bool hovered) override;
  // Motion studies and contact sets (mitcad#454; MainWindowMotion.cpp).
  void openMotionStudy(const QString& name) override;
  void editContactSet(const QString& name) override;
  const Selection& isolation() const override { return m_isolation; }
  void setOriginShown(bool shown) override;
  bool originShown() const override { return m_originShown; }
  QString documentFolder() const override;
  QString exportStartFolder(const QString& fallback) const override; // mitcad#7912
  QString projectFolder() const override { return m_project.isProject() ? m_project.root : QString(); }
  // Editing the Bill of Materials (mitcad#3538; files/MainWindowProjectBom.cpp):
  // the project's designs, read and changed in their own windows or files,
  // and its part numbering.
  std::shared_ptr<build::ProjectBomHost> projectBom() override;
  // A design open in a window (this one or another tab); null when none has it.
  MainWindow* windowOfDesign(const QString& file);
  // Save gives the design's parts that are new since its file was saved
  // the project's next part numbers, while the project numbers its parts
  // (mitcad#3538): one undo step before the file is written.
  void assignNewPartNumbers();
  // A design opened, saved or changed (mitcad#1135; files/MainWindowPrint.cpp).
  bool designOpen() const override;
  // Material Library… of the Material tool (mitcad#1250; files/MainWindowPrint.cpp).
  void openMaterialLibrary(std::function<void()> closed) override;
  // Edit Materials… and Edit Appearances… of the tools' pickers
  // (mitcad#1415; files/MainWindowPrint.cpp).
  void editMaterialsOn(const QString& key, std::function<void()> closed) override;
  void editAppearancesOn(const QString& id, std::function<void()> closed) override;
  void exportFlatPattern(const QString& body) override;
  // Save As Mesh (mitcad#734; files/MainWindowSaveAsMesh.cpp).
  void saveAsMesh(const Selection& items) override;
  QString saveAsMeshBlocked(const Selection& items) const override;
  // Export… of the context menus (mitcad#2298; files/MainWindowFiles.cpp).
  void exportItems(const Selection& items) override;
  QString exportBlocked(const Selection& items) const override;
  // Save Component as Design (mitcad#1057; files/MainWindowSaveComponent.cpp).
  void saveComponentAsDesign(const QString& component, const QString& name) override;
  // New Component's In Its Own File (mitcad#6002; files/MainWindowSaveComponent.cpp).
  bool newComponentInOwnFile(const QString& name, bool editInPlace) override;
  // The file a component is written to as a design of its own (Save
  // Component as Design, New Component's In Its Own File): the project
  // picker in a project with versions, else the file dialog in the
  // design's folder, `shown` the proposed name; with `replace` the offer of
  // the project's parts folder for a file the link would not follow; the
  // refusal of the design's own file and of a file a component is linked
  // from. Absolute; empty when cancelled or refused (said in a `title`
  // message; `logName` names the work in the log). `*picked`: chosen in
  // the project picker.
  QString askComponentDesignFile(const QString& title, const QString& logName, const QString& shown, bool replace,
                                 bool* picked);
  // Save as Single Body (mitcad#3421; files/MainWindowSaveComponent.cpp).
  void saveAsSingleBody(const QString& occurrence, const QString& name) override;
  // Linked designs (mitcad#1416; files/MainWindowLinks.cpp): Open Linked
  // Design, Update Link and Update All Links.
  void openLinkedDesign(const QString& component) override;
  bool linkWithoutAccess(const QString& link) const override;
  // Open Source Design of a library part (mitcad#1812): the source's
  // design written to the cache and opened read-only.
  void openLibrarySource(const QString& source) override;
  void updateLink(const QString& component) override;
  void useSourceName(const QString& component) override; // mitcad#7917
  // Update Link's preview (mitcad#3643, files/MainWindowLinks.cpp): the
  // items an update of one link (`all` false) or every link would leave
  // broken, Update or Cancel; true for Update.
  bool confirmLinkUpdateBreaks(bool all, const QJsonArray& broken);
  // A command that reads links again (update_link, set_link_path) with that
  // question, and its lines in the status bar; `logName` names it in the
  // log. False when it was refused or cancelled.
  bool runLinkUpdate(QJsonObject command, bool all, const QString& logName);
  // Re-attach… of a feature (mitcad#3643, files/MainWindowLinks.cpp).
  void reattachFeature(const QString& uid) override;
  // Choose Linked Parts… (mitcad#2130, files/MainWindowLinks.cpp).
  void chooseLinkedParts(const QString& component) override;
  // Locate Missing File… (mitcad#2658, files/MainWindowLinks.cpp).
  void locateMissingFile(const QString& component) override;
  // Resolve Missing Links… (mitcad#7826, files/MainWindowMissingLinks.cpp).
  void resolveMissingLinks() override;
  // Board Options… (mitcad#2847, files/MainWindowBoard.cpp).
  void editBoardOptions(const QString& component, const QString& name) override;
  // Edit in Place (mitcad#2321, files/MainWindowEditInPlace.cpp): the
  // linked design of `component` edited inside this design, in its own
  // document (its tab's, lent while the mode lasts, or read without a tab);
  // Finish Edit in Place gives this design back, which takes the design's
  // bodies as one undo step.
  void editInPlace(const QString& component) override;
  void finishEditInPlace() override;
  bool editingInPlace() const override { return m_inPlaceHolder.has_value(); }
  QString inPlaceOccurrence() const override { return m_inPlaceHolder ? m_inPlaceOccurrence : QString(); }
  // Update Assembly Projections (mitcad#3496, files/MainWindowEditInPlace.cpp):
  // the projections of assemblies linked to their files moved to where
  // their sources are now, each assembly read from its file (the holder's
  // own document while editing in place); a missing one repaired with a
  // file the user chooses.
  void updateAssemblyProjections();
  bool hasAssemblyProjections();
  // Drawings kept in the design (mitcad#707; drawings/MainWindowDrawings.cpp):
  // one opened over the 3D view, a new one in a component's Drawings folder
  // (the root's: "C0") opened at once.
  void openDrawing(const QString& uid) override;
  void createDrawing(const QString& component) override;
  // Create Drawing (`component`'s, the root's "C0"); `fromSelection`
  // (File › Create Drawing, mitcad#2399): of the root's bodies and
  // occurrences selected, when there are any (selectionDrawingSubject).
  // `flatBody` (Create Drawing of Flat Pattern, mitcad#2446): the drawing
  // is named for that sheet-metal body's Flat Pattern, which is placed on
  // it at once (a cut sheet: of that body).
  // `explode` (Create Instructions… of the Explode panel, mitcad#7285): the
  // dialog opens at the kind Assembly Instructions with that exploded view.
  void createDrawingOf(const QString& component, bool fromSelection, const QString& flatBody = QString(),
                       const QString& explode = QString());
  // The drawing of assembly instructions the dialog chose (mitcad#7285),
  // opened at once.
  void createInstructions(const QString& component, const QJsonObject& chosen);
  // Create Instructions… (mitcad#7285): Create Drawing for an exploded view
  // of its component.
  void createInstructionsOf(const QString& explode);
  // Create Drawing of Flat Pattern (mitcad#2446; the Flat Pattern row's
  // menu, the Sheet Parts tab): a new drawing of the root, asked for as
  // Create Drawing asks, with `body`'s Flat Pattern placed at Fit the Sheet.
  void createFlatPatternDrawing(const QString& body) override;
  // Whether the open drawing's Flat Pattern View has a Flat Pattern to show
  // (mitcad#2446, drawings::flatPatternChoices); not without a drawing.
  bool drawingHasFlatPattern() const;
  drawings::SelectionSubject selectionDrawingSubject() const;
  bool isDrawingOpen() const override { return drawingOpen(); }
  // The open drawing's title block being edited, kept before a Delete that
  // takes the drawing away (mitcad#6420; drawings/MainWindowDrawings.cpp).
  bool keepBeforeDelete(const QJsonArray& commands) override;
  // A drawing's sheet drawn in a job (mitcad#1997, DocumentSession::queryAsync).
  bool queryInJob(const QString& label, const QJsonObject& query, QObject* context, QueryDone done) override;
  bool stopQueryInJob(const QString& label, const QObject* context) override;
  // Waited for behind the progress dialog (mitcad#6561, DocumentSession::runReadJob; MainWindowJobs.cpp).
  bool queryWithProgress(const QString& label, const QString& stage, const QJsonObject& query,
                         QJsonObject& answer) override;
  QJsonArray selectedModelBodies() const override;
  // Light bulbs in every mode (mitcad#295; MainWindowVisibility.cpp).
  bool runVisibilityCommands(const QJsonArray& commands, const QString& label) override;
  QString activeCommandName() const override;
  // The Browser's eye swipe (mitcad#5167; MainWindowVisibility.cpp).
  int visibilityMark() const override;
  bool joinVisibilitySteps(int mark, const QString& label) override;
  void takeBackVisibilitySteps(int mark) override;
  bool chooseInCommand(const QString& command, const QString& input, const QString& value) override;
  bool confirmCommand(const QString& command) override;
  void chooseFileInCommand(const QString& input, const QString& title, const QString& filter) override;
  // The print windows beside 3D Print (mitcad#655; files/MainWindowPrint.cpp).
  void commandInputsChanged() override;
  bool editSketchInCommand(const QString& commandId, const QString& input, const QJsonObject& command) override;
  bool editSketchFromCommand(const QString& commandId, const QString& sketch) override;
  bool canChangePrintSettings() const override;
  // Change Parameters while a sketch or a feature is edited (mitcad#564;
  // MainWindowParameterEdits.cpp).
  bool runParameterCommand(const QJsonObject& command) override;
  ParameterEditScope parameterScope() const override;
  // Annotations (mitcad#702; MainWindowAnnotations.cpp).
  void openAnnotations() override;
  // Image references (mitcad#782; MainWindowImageReferences.cpp): one in
  // the Image Reference panel; calibrated by two points clicked on it and
  // a typed distance (when `name` is empty, the shown image the first click
  // lands on).
  void editImageReference(const QString& name) override;
  // Sketch blocks (mitcad#2110, MainWindowSketchBlocks.cpp).
  void editSketchBlock(const QString& name) override;
  void calibrateImageReference(const QString& name) override;
  // Decals (mitcad#2244; MainWindowDecals.cpp): one in the Decal panel.
  void editDecal(const QString& name) override;
  // The user's session ends (mitcad#5442, framework/SessionEnd.hpp;
  // files/MainWindowAutosave.cpp): the design's recovery copy written now
  // (and a design edited in place's); `ending`: kept for the next start.
  void writeRecoveryCopy(bool ending);
  // A graphics driver reset was found (mitcad#5587, OcctViewer's
  // graphicsReset): every open design's recovery copy written at once, so
  // that a hang or a crash after it loses nothing (files/MainWindowAutosave.cpp).
  // Also when a view says that its graphics are lost.
  void writeRecoveryCopiesAfterGraphicsReset();
  // The model's state after a finished change is kept for a recovery copy
  // that must be written while the document cannot be read (mitcad#5863,
  // AutosaveManager::holdState): at every change of the session.
  void holdRecoveryState();

protected:
  void keyPressEvent(QKeyEvent* event) override;
  void closeEvent(QCloseEvent* event) override;
  // Files dropped on the window are opened or imported (U6).
  void dragEnterEvent(QDragEnterEvent* event) override;
  // Each move over the window accepted as the enter was (mitcad#2289): a
  // move that nobody accepts refuses the drop where it is.
  void dragMoveEvent(QDragMoveEvent* event) override;
  void dropEvent(QDropEvent* event) override;
  // A window whose size changes once it shows logs its layout again
  // ("Window layout: ...", mitcad#560): UI tests check that what the docks
  // show never makes the window grow.
  void resizeEvent(QResizeEvent* event) override;

private:
  friend class WindowManager;
  WindowManager* m_windowManager = nullptr;
  bool m_nativeUi = false;
  mutable QSize m_loggedWindowSize; // the size the last "Window layout:" line gave (logLayout)
#ifdef MITCAD_MACOS_NATIVE_UI
  void createNativeWindow();
  void refreshNativeWindow();
  void refreshNativeActions();
  void refreshNativeInspector();
  void refreshNativeProjects();
  bool requestNativeClose();
  void nativeAction(const QString& id);
  std::unique_ptr<NativeMacWindow> m_nativeWindow;
  std::unique_ptr<NativeCommandForm> m_nativeForm;
  std::unique_ptr<NativeWidgetView> m_nativeIdleForm;
  std::unique_ptr<NativeWidgetView> m_nativeSketchFooterForm;
  QPointer<QWidget> m_nativeSketchFooter;
  std::unique_ptr<NativeWidgetView> m_nativeProjectsForm;
  std::unique_ptr<NativeWidgetView> m_nativeConfigurationForm;
  bool m_nativeProjectsShown = false;
  QHash<QString, QPointer<QAction>> m_nativeActions;
  QHash<QString, BrowserNode> m_nativeNodes;
  QByteArray m_nativeSnapshotKey;
  bool m_nativeCanRename = false;
  bool m_nativeCanToggleVisibility = false;
  QPointer<QWidget> m_nativeIdlePage;
  QPointer<ComputeProgress> m_nativeProgress;
  quint64 m_nativeJobGeneration = 0;
  bool m_nativeClosingCommand = false;
  QString m_nativeFocusInput;
  // The navigation bar in the AppKit window (mitcad#1099,
  // MainWindowNavigationBar.cpp).
  void createNativeNavigationBar();
#endif
  using Mode = DocumentSession::Mode;
  QString mcpBlockedReason(bool editing) const;
  // Why a call that changes the design waits: the window closing, or the
  // open dialog by its title with how to go on (mitcad#1725); empty when
  // neither.
  QString mcpDialogReason() const;
  // Live MCP (mitcad#265): busy refusals, a sketch's commands through its
  // session, the agent's undo labels, Save, and the ui_* tools.
  void mcpRefuseBusy() const;
  // What the progress says while an agent's long query runs as a model job
  // (mitcad#2540), by the query's name.
  static QString mcpQueryStage(const QString& job);
  // One command of model_command: through the model, or the sketch being
  // edited; false with the reason when it is refused (mitcad#689).
  bool mcpModelStep(const QJsonObject& request, QJsonObject* answer, QString& reason);
  bool mcpSketchStep(const QJsonObject& request, QJsonObject* answer, QString& reason);
  // Undoes the steps after `depth` (a refused array entry); how many.
  int mcpUndoTo(int depth);
  // The document as a command result compares it (mcp_snapshot_queries):
  // before the command, or `after` it with the boxes of the bodies `before`
  // (its compact JSON, or empty) does not have at their versions.
  QJsonObject mcpSnapshot(bool after, const QByteArray& before) const;
  // model_export into a folder for designs (mitcad#689).
  QJsonObject mcpExport(const QJsonObject& arguments);
  // model_insert_board: a circuit board linked from its file in a folder
  // for designs, its 3D models read only there (mitcad#2648).
  QJsonObject mcpInsertBoard(const QJsonObject& arguments);
  // model_import: a mesh or CAD file from a folder for designs, or its
  // bytes sent inline, read in with import_file (mitcad#4405).
  QJsonObject mcpImport(const QJsonObject& arguments);
  // model_render: the headless server's picture of the design (mitcad#1487),
  // drawn as a model job with the progress and its Cancel (mitcad#5519).
  QJsonObject mcpRender(const QJsonObject& arguments);
  void mcpLabelAgentChange(int depthBefore);
  QJsonObject mcpSave(const QJsonObject& arguments);
  QJsonObject mcpUiState();
  // ui_state's message_band (mitcad#4286): what the message band shows of
  // the window's MessageCenter, which a later status line may not say: null
  // when it shows nothing, else `shown` (full or stub), `text`, `level`,
  // `time` and, for an error about something, `subject`.
  QJsonValue mcpMessageBand() const;
  // ui_close_message (mitcad#4286): the message shown in full closed as the
  // band's close button closes it (MessageCenter::close), logged `Message
  // band closed by an agent: <level> <text>`; `closed` false when none was
  // shown in full. With the band's state after it.
  QJsonObject mcpCloseMessage();
  QJsonObject mcpLog(const QJsonObject& arguments) const;
  QJsonObject mcpScreenshot(const QJsonObject& arguments);
  // ui_screenshot's size of an offscreen render (width, height, aspect;
  // mitcad#689), none for the view as it is.
  std::optional<QSize> mcpScreenshotSize(const QJsonObject& arguments, int maxSize) const;
  // Whether the 3D view is on the screen (mitcad#6143). BackgroundTab:
  // another design's tab of its window is in front. Hidden: its window is
  // minimized, hidden or (macOS) covered. The view then draws no frames.
  enum class ViewPlace { Shown, BackgroundTab, Hidden };
  ViewPlace viewPlace();
  // The 3D view's frame with the widgets over it (the sketch overlay, the
  // orientation cube's buttons, the rendered view's picture), as the user
  // sees it; the version watermark (mitcad#1209) only with `watermark`.
  // `offscreen`: the frame drawn for the picture (OcctViewer::
  // offscreenFrame), for a view that is not on the screen.
  QImage viewPicture(bool watermark, bool offscreen = false);
  // The window's own picture with the view's frame in it (the window's
  // grab lacks what the view draws with OpenGL) and the cards over the
  // view; ui_screenshot's window and Send Feedback on a Region's picture
  // when the screen's is blank (mitcad#3961).
  QPixmap windowPictureWithView(bool watermark);
  QJsonObject mcpSelect(const QJsonObject& arguments);
  QJsonObject mcpUiCommand(const QJsonObject& arguments);
  // Open into the window from an allowed folder, and the view's camera
  // (mitcad#402, mitcad#405).
  QJsonObject mcpOpen(const QJsonObject& arguments);
  // document_new (mitcad#1266): an empty design in a window of its own
  // beside this one, made in a folder for designs (a project's as New
  // Design makes it) or untitled.
  QJsonObject mcpNew(const QJsonObject& arguments);
  QJsonObject mcpCamera(const QJsonObject& arguments);
  QJsonObject mcpCameraJson() const;
  // Scene-aware navigation (mitcad#3224, GitHub mitcad/Mitcad#934;
  // MainWindowMcpNavigation.cpp, docs/mcp.md "Scene-aware navigation").
  // A camera as ui_camera's `camera` gives it.
  QJsonObject mcpCameraJson(const CameraState& camera) const;
  // ui_camera's `viewport`: the view's aspect and size, the pointer in the
  // view's normalized coordinates (null outside the view) and whether this
  // design's window is the active one.
  QJsonObject mcpViewportJson() const;
  // The pointer in the view's normalized coordinates (the middle 0, 0; the
  // lower left -1, -1; the upper right 1, 1), never clamped: none outside
  // the view or over another window.
  std::optional<QPointF> mcpViewCursor() const;
  // ui_camera with `motion` (`move` or `end`): a pose of a stream, applied
  // at most one per drawn frame.
  QJsonObject mcpCameraMotion(const QJsonObject& arguments, const QString& motion);
  // ui_pick and ui_bounds: read-only, in a sketch or a command too; the
  // selection and the hover stay as they are.
  QJsonObject mcpPick(const QJsonObject& arguments);
  QJsonObject mcpBounds(const QJsonObject& arguments);
  // ui_state's sketch plane and the rotation lock (mitcad#3224).
  void mcpAddNavigationState(QJsonObject& state) const;
  // ui_navigate (mitcad#3226, MainWindowMcpNavigate.cpp, docs/mcp.md
  // "Navigating with six axes"): six axes given to the 3D mouse's
  // navigation (SpaceMouseController::navigate), as the device's would be;
  // the motion stops at zero axes or when no call comes for 100 ms.
  QJsonObject mcpNavigate(const QJsonObject& arguments);
  // A ui_camera call that sets the camera ends ui_navigate's motion first:
  // the set is where the camera stays.
  void mcpEndNavigationFor(const QJsonObject& cameraArguments);
  // The corners of the boxes of entities as the view shows them; false with
  // `missing` naming one that must be in the model and is not.
  bool mcpItemCorners(const Selection& items, std::vector<gp_Pnt>& corners, QString* missing) const;
  // The 3D mouse's Orbit center Selection (mitcad#4007,
  // MainWindowSpaceMouseOrbit.cpp): the selected faces, edges, points,
  // bodies and components where the view shows them, as Object mode turns
  // about them; none outside the idle mode, while a job computes the model,
  // or when nothing selected has a place.
  std::optional<SpaceMouseSelectionCenter> spaceMouseSelectionCenter() const;
  // View > Fit (mitcad#405): the selection when something with a shape is
  // selected outside commands and sketches, the shown bodies when the
  // design isolates some, otherwise everything shown.
  void fitView();
  // The same framing on given items (mitcad#6964, DocumentHost), and the
  // box of what they show; void for nothing.
  bool canFrameItems(const Selection& items) const override;
  bool frameItems(const Selection& items) override;
  Bnd_Box itemsBox(const Selection& items) const;

  void registerCommands();
  // The menu bar from the command layout (mitcad#1951,
  // MainWindow.cpp): built once, filled again when the layout
  // changes; the code's entries (Open Recent, About, the Window menu, the
  // View menu's panels) by their extras' keys.
  void createMenus();
  void buildMenuBar();
  void fillLayoutMenu(QMenu* menu, const std::vector<LayoutEntry>& entries, const QString& place);
  // An extra of a menu (Open Recent, About, the Window menu); true when the
  // separator before it stays although it added nothing yet (the View
  // menu's panels, appended by their code).
  bool addMenuExtra(QMenu* menu, const QString& key);
  // View › Panels (mitcad#1975): a panel's show-and-hide entry, which its
  // code makes (Projects, Browser, Timeline, Command, Chat), kept across the
  // menu's refills and shown in the submenu in the order of `rank` (0
  // Projects ... 4 Chat), before the layout's Comments….
  void addPanelEntry(QAction* action, int rank);
#ifdef MITCAD_MAC_UI
  void fillWindowMenu(QMenu* window);
#endif
  void createRibbon();
  // The Docked layout's top (mitcad#2082, Windows and Linux): the top bar
  // (`titleBar`, the Floating layout's title row) at the window's top and
  // under it the toolbar panel (the ribbon, Ribbon::setPanel) across the
  // window, both in the "ribbonToolbar" tool bar above the docks.
  void createDockedTopBar(TitleBar* titleBar);
  // The Docked top bar's parts in the window's coordinates, for UI tests,
  // when they changed: "Docked top bar: window 1280x800, view top 180;
  // titleRow 6,0 1268x36; titleQuickAccess 8,1 330x34; titleMenu 12,3 28x30; ...; ribbon
  // 12,44 1256x128; ribbonWorkspace ...; ribbonTabs ...; ribbonSearch ...;
  // ribbonGroup_SOLID/CREATE ..." (the title row's and the panel's part
  // names, as the Floating layout's "Floating cards: ..." has them).
  void logDockedTopBar();
  void createPanels();
  void createIdlePage();
  // Floating chrome: the panels as cards over the view.
  void createFloatingPanels();
  // The timeline's place in either layout (mitcad#1492): the timeline, and
  // in sketch mode the sketch's items in creation order instead
  // (sketch::SketchItemList); updateTimelinePlace shows the one that
  // belongs there, logging "Sketch item list in the timeline's place" and
  // "Timeline back in its place".
  QWidget* createTimelinePlace();
  // Floating: lets the place follow the height of its page in sight
  // (mitcad#1760); Docked: the panel keeps the timeline's height.
  void sizeTimelinePlace(bool sketching);
  void updateTimelinePlace();
  int commandContentHeight() const;
  void updateCommandCard();
  // The message history (mitcad#1042) above `anchor` (the window's
  // coordinates), opened by `opener`; closed again when it is open.
  void toggleMessageHistory(const QRect& anchor, QWidget* opener);
  bool isAvailable(const CommandDef& def) const;
  // Whether `def` is a sketch command that ends the running command whose
  // picks apply at once (mitcad#3836: Project), as it ends a sketch tool:
  // trigger ends that command, keeping what it applied, then starts `def`.
  bool endsPickApplyingCommand(const CommandDef& def) const;
  // Whether such a command runs, started in a 2D sketch.
  bool pickApplyingInSketch() const;
  // Why isAvailable says no, for a disabled button's tooltip (the
  // quick-access group, mitcad#1090); empty when it is available.
  QString unavailableReason(const CommandDef& def) const;
  // The command search's row for a command the mode alone keeps from
  // running (mitcad#1681): "Open a sketch first: Create Sketch (Alt+S)",
  // "Finish the sketch first: ..."; empty otherwise.
  QString modeHint(const CommandDef& def) const;
  // A Model action marked inSketch (Edit Parameters, mitcad#2951) while a
  // 2D sketch is open: it runs with the sketch left open.
  bool runsInOpenSketch(const CommandDef& def) const;
  // A Model feature marked finishesSketch (Intersection Curve, mitcad#4713)
  // while a 2D sketch is open: available there, its start finishes the
  // sketch first.
  bool finishesOpenSketch(const CommandDef& def) const;
  void updateActions();
  void trigger(const QString& id) override;
  // The same, with what started it (CommandDef::placeForKey).
  void triggerBy(const QString& id, CommandOrigin origin);
  // The sketch tool on (SketchController::toolChanged) shows checked on the
  // ribbon and the palette: its command's action (mitcad#1027).
  void markSketchTool(const QString& toolName);
  // Opens a command's panel, or an edit's of the feature `editUid`. Afterwards
  // either its session and panel are the window's, or the reason is shown, the
  // mode is what it was and an edit's roll-back is taken away (mitcad#8175).
  // `analysis`: an analysis to edit instead (an entry of the `analyses`
  // query, mitcad#41).
  void startFeatureCommand(const CommandDef& def, const QString& editUid = QString(),
                           const QJsonObject& analysis = QJsonObject());
  // startFeatureCommand's end: the started session's panel, shown in its place.
  void showCommandPanel(CommandSession* session, const CommandDef& def, const QString& editUid,
                        const QJsonObject& analysis, bool onSheet, const QString& preselectionNotice,
                        const QString& sketchLeft);
  // The command that can edit a feature, and the feature's name.
  const CommandDef* editorOf(const QString& uid, QString* name = nullptr) const;
  // Says that a feature to edit could not be read, and logs why.
  void showFeatureNotRead(const QString& uid, const QString& failure);
  // The feature that made a view item (SelectionItem::creatingFeature) when
  // editFeature opens an edit of it: a Form (Edit Form) or a feature with
  // an editor (editorOf); empty otherwise. The one rule of the context
  // menu's Edit <feature> and of a double-click on the item in the view
  // (mitcad#4143); `name` gets the feature's name.
  QString editableFeatureOf(const SelectionItem& item, QString* name = nullptr) const;
  void onCommandFinished(bool committed);
  void confirm();
  void cancel();
  // Enter repeats the last command (mitcad#1620): whether it is available
  // now (its action enabled), and the OK action's (Enter's) state for the
  // mode, the last command and the focus. Only in the 3D view: not in a
  // sketch, nor in an open drawing (mitcad#4632).
  bool repeatableCommand() const;
  void updateConfirmEnabled();
  // The command Repeat starts now (mitcad#4632): the last command of the
  // environment shown, while it is available. In an open drawing its last
  // drawing tool, while no drawing tool is on; in a sketch the sketch's
  // (repeatableSketchCommand), while no 2D tool runs and no value editor
  // is open; in the 3D view the model's, with no panel open. Null when
  // there is none.
  const CommandDef* repeatTarget() const;
  // Repeat's action follows a tool started or ended in a sketch or a
  // drawing, which updateActions does not hear of.
  void updateRepeatEnabled();
  // A start that trigger takes: the last command of its environment
  // (repeatEnvironmentOf), the 3D view's or the open drawing's.
  void rememberRepeatStart(const CommandDef& def);
  // Middle click accepts (mitcad#4136, OcctViewer::setMiddleClickAccepts):
  // whether a still middle click in the view is OK now (a command panel
  // open, a 2D sketch tool or value editor, a 3D sketch tool), and that OK:
  // the panel's OK or Enter in the sketch tool, never Finish Sketch nor a
  // repeat.
  bool middleClickAccepts() const;
  void acceptByMiddleClick();
  // Starts the last command again (repeatCommand) and logs it, naming the
  // key that did it (`Repeat Extrude (Enter)`; none from the command
  // search or MCP), with `repeat <id>` among the error report's recent
  // actions (mitcad#1620, the command Repeat's key mitcad#2052).
  void repeatLastCommand(const QString& id, const QString& key);
  // Repeat (Enter, the view's context menu): starts command `id` again, its
  // panel from the settings of its last OK, the selections empty
  // (mitcad#1686).
  void repeatCommand(const QString& id);
  // Repeat in a sketch (mitcad#2659, MainWindowContextMenu.cpp): a feature
  // command's start is remembered as the model's last command, or, for a
  // sketch command, as the sketch's (rememberSketchCommand: a new panel of
  // the SKETCH tab, no edit); a sketch tool's start is remembered by
  // markSketchTool and the 3D sketch's in trigger. The sketch's context
  // menu offers the sketch's last command while it is available and no 3D
  // sketch tool runs (repeatableSketchCommand), first, as Repeat <name>.
  void rememberStartedCommand(const CommandDef& def, bool fresh);
  void rememberSketchCommand(const QString& id);
  const CommandDef* repeatableSketchCommand() const;
  // With `focus` (sketchMenuFocus), only when the command applies to it
  // (sketchFocusTakes, mitcad#5781).
  void addSketchRepeat(QMenu& menu, QStringList& entries, const SelectionItem& focus = SelectionItem());
  // The one item a right click in the edited 2D sketch is for, alone
  // (mitcad#5781, GitHub mitcad/Mitcad#1812 and #1815): a line other than
  // an axis hit directly, or a placed dimension's value, and the selection
  // that item alone. Invalid otherwise (empty space, another pick, several
  // items, a running command, a 3D sketch): the menu is the general one.
  SelectionItem sketchMenuFocus(const SelectionItem& item, const QPoint& globalPosition) const;
  // Whether the command `id` applies to the focused item alone: the line's
  // or the dimension's own actions by name, or a feature or sketch command
  // whose first input takes that one item as the command starts
  // (commandTakesAlone).
  bool sketchFocusTakes(const QString& id, const SelectionItem& focus) const;
  // A command available now whose first selection input takes `item`
  // alone: one item is enough for it (its `min`, not Convert to Curve's
  // two pieces or Equal Spacing's three objects), and its pick rule takes
  // the item in the inputs' start state (Extrude: a curve that bounds no
  // area). Its later inputs (a distance, a mirror line) are picked after.
  bool commandTakesAlone(const CommandDef& def, const SelectionItem& item) const;

  // Model access. command() runs a model command as a job (MainWindowJobs.cpp)
  // and throws rust::Error when the model rejects it, ComputationCancelled
  // when the user cancelled it, ModelBusy during another job.
  QJsonObject command(const QJsonObject& command);
  // The document, for reading it on this thread: not while a job computes
  // it (a programming error; ModelBusy).
  const Document& idleDocument() const;
  // Background computation (P7, MainWindowJobs.cpp). runJob runs `job` on
  // the worker thread and waits for it here: briefly without anything else,
  // then drawing while input waits in Qt's queue, and after 400 ms with a
  // modal progress dialog whose Cancel asks the job to stop. True when the
  // job ran to its end; false when it failed after a cancel request (what
  // it ran was then rejected and changed nothing); any other exception of
  // the job comes out here. The job may use only what it is given, and the
  // documents it computes report to job.control() (AttachedJob). `stage`
  // is what the dialog says the job does; the job may change it. Jobs
  // logged WhenSlow log their start and end only when they take longer
  // than the first, blocked wait (model commands, which are mostly quick).
  using JobLog = DocumentSession::JobLog;
  bool runJob(const QString& label, const QString& stage, const std::function<void(ModelJob&)>& job,
              JobLog log = JobLog::Always);
  void waitForJob(const QString& label, ModelJob& job, const QElapsedTimer& clock, bool& logged);
  // Jobs behind one progress dialog (Insert Component of several designs,
  // mitcad#5090, as the import of several files has one): between
  // beginJobBatch and endJobBatch every job's wait shows the batch's
  // dialog, made once the batch has run as long as a job waits for its own,
  // with the batch's stage (setJobBatchStage) and time, kept between the
  // jobs. Its Cancel stops the job running, and jobBatchCancelled tells the
  // batch to start no more. pauseJobBatch hides the dialog for a question;
  // the next job's wait shows it again.
  void beginJobBatch(const QString& stage);
  void setJobBatchStage(const QString& stage);
  void pauseJobBatch();
  bool jobBatchCancelled() const;
  void endJobBatch();
  // The batch's dialog shown now, not once the batch has run long enough,
  // and drawn before this returns: for a step on the UI thread known to
  // take long (a dense sketch's entry, mitcad#6364). `label` names it in
  // the log.
  void showJobBatch(const QString& label);
  bool jobBatchShown() const;
  ComputeProgress* makeBatchDialog(const std::shared_ptr<JobBatch>& batch);
  std::shared_ptr<JobBatch> m_jobBatch;
  // While set, a job waited for leaves the 3D view free (Generate, Simulate):
  // no dialog, but a small card beside the row this gives (ViewWait).
  ViewWait::RowOf m_viewWaitRow;
  // How a new document comes to the window: read or made on the worker.
  using DocumentMaker = std::function<rust::Box<Document>(ModelJob&)>;
  // Makes a new document the window's: `make` reads or makes it, then it is
  // computed, all as a job named `label`; the window's document stays as it
  // was when that fails (false, the reason in error) or is cancelled (false,
  // error empty). `handedOver`: a store of results the import process
  // handed over (F3dImport::handedOverResults, mitcad#413), which the
  // computation takes them from instead of evaluating them again.
  bool installDocument(const QString& label, const QString& path, const DocumentMaker& make,
                       QString& error, const QString& handedOver = QString());
  // Another design in the window (installDocument, mitcad#1174): the
  // previous design's message goes from the status line and the message
  // band, its stub too; the history keeps it. Logged `Status line cleared
  // (another design)` and `Message band cleared (another design)`.
  void clearDesignMessages();
  // The status line empty (another design, an error put right).
  void clearStatusLine();
  // What errors were about was put right (mitcad#2181,
  // MessageCenter::resolve): an error about `subject` or a subject within
  // it goes from the message band and the Docked status line. Logged
  // `Status line cleared (put right)` for the status line.
  void resolveMessages(const QString& subject);
  // A model command succeeded (mitcad#3715, mitcad#7729): what it puts
  // right (MessageLog::subjectsPutRight), at once, or with the step of
  // several it is in once that succeeded (m_heldResolves).
  void resolveCommand(const QJsonObject& command);
  // An error shown about a failed feature that computes now (mitcad#2181):
  // put right, after the design was read again (refreshScene).
  void resolveFixedFeatureErrors();
  // runParameterCommand without its message subject (mitcad#2181).
  bool runParameterCommandIn(const QJsonObject& command, const QString& name);
  // The result store (P7d, framework/ResultCache.hpp): the document's
  // results that were costly to compute go to the store as a job, for the
  // document named `label` (after Save); and what a recompute took from
  // it and what was stored, logged.
  void persistResults(const QString& label);
  void reportStored(const QJsonObject& recomputed, const QJsonObject& persisted);
  // Preferences changed the caches: the document uses the store and the
  // memory budget as they say.
  void applyCacheSettings();
  // Help > Diagnostics (framework/CacheDiagnostics.hpp).
  void showDiagnostics();
  void showConnectAssistant();
  // Starts Mitcad again (Preferences' Layout, mitcad#419): the window
  // closes as when Mitcad quits (the design saved or asked about) and the
  // design, when it has a file, opens in the new one; nothing when the close
  // is cancelled.
  void restartApplication();
  // Shows what the command's recompute did; true when nothing failed.
  bool reportRecompute(const QJsonObject& result, double milliseconds);
  // A new component placed beside a component that takes none (mitcad#292):
  // the reply's warning shown as a hint, also when its command finishes.
  void notePlacement(const QJsonObject& result);
  // A feature's own parameters an edit kept as user parameters
  // (mitcad#1536): the reply's notes shown as a hint, also when its command
  // finishes, and logged.
  void noteKeptParameters(const QJsonObject& result);
  // Hidden occurrences a command showed so that what it added can be seen
  // (mitcad#1995, the reply's `shown_parents`): said in words as a hint,
  // also when its command finishes, and logged. New content an isolation
  // left out added to it (mitcad#4050, the reply's `isolated_added`): said
  // the same way. `command`: the model command's name (a body or a
  // component was added).
  void noteShownParents(const QString& command, const QJsonObject& result);
  // An `insert_component` that succeeded outside a dialog's preview
  // (mitcad#5418): the Browser folds the inserted occurrence's rows
  // (BrowserPanel::foldInserted, the reply's `occurrence`).
  void noteInserted(const QString& command, const QJsonObject& result);
  // The first occurrence an insert placed in an empty component, grounded
  // as the base (mitcad#5831, the reply's `grounded`: `occurrence` and its
  // Browser `name`): said once, as information, after what the insert's
  // own handler says, and logged.
  void showGroundedBase(const QJsonObject& grounded);
  // What the feature's panel pointed out, said once more when the feature
  // is added or edited (mitcad#2810, the reply's `remarks`: a Combine that
  // leaves the solid geometry unchanged): information, also when its
  // command finishes, and logged; a recompute says nothing of it.
  void noteRemarks(const QString& command, const QJsonObject& result);
  int undoDepth() const;
  // The undo steps made from now on, or since the depth was `start`
  // (mitcad#6469): taken back or joined into one.
  UndoSteps undoSteps();
  UndoSteps undoSteps(int start);
  // Takes them back, kept for no Redo, with the last error left as the
  // action's failure set it (lastError(), lastCancelled()); how many went.
  int takeBack(const UndoSteps& steps);

  void recompute();
  void showBodies();
  // The shown bodies' display meshes made again and drawn anew, once the
  // model is idle (Preferences > Display > Small circles changed,
  // mitcad#879; MainWindowDisplayMeshes.cpp).
  void remeshDisplay();
  void showProfiles();
  // Whether a command's active input takes the 3D sketches' closed flat
  // loops out of their sketch planes (InputDef::spatialLoops, mitcad#7383):
  // showProfiles draws them among the profiles for that time.
  void followSpatialLoops(bool takes);
  bool hasSpatialSketch() const;
  void refreshAutoselect();
  void showSketches();
  // Show Dimensions of a sketch's row (mitcad#1772): the dimensions of the
  // shown sketches that have it on and are not edited, drawn over the view
  // where showSketches draws the sketches (called at its end). None while
  // a command's active input picks profiles (m_profilePick, mitcad#5900).
  void showSketchDimensions();
  // For UI tests, when it changes: where the edited sketch's origin is in
  // the design for its curves and for its dimensions and constraints
  // (mitcad#6125).
  void logEditedSketchPlace();
  // A double-click on such a dimension: its sketch opened and the
  // dimension's value editor.
  void editShownDimension(const QString& sketch, const QString& dimension);
  void showDatums();
  // Whether showDatums leaves out the planes' squares (mitcad#3315): a 2D
  // sketch is edited and Preferences › Sketch's Hide planes while sketching
  // is on. The origin planes and construction planes only; axes, points,
  // coordinate systems and the light bulbs stay as they are.
  bool sketchHidesPlanes() const;
  // The datums' pick places for UI tests (showDatums; again when the camera
  // comes to rest, when they changed).
  void logDatumPlaces();
  QVector<QJsonObject> m_loggedDatums;
  QString m_loggedDatumPlaces;
  // The last "Design origin … in the view; the Origin folder's light bulb …"
  // line (showDatums, mitcad#739).
  QString m_loggedOriginState;
  // The last "Construction shown: …" line (showDatums, mitcad#1287).
  QString m_loggedConstruction;
  // The last "Origin drawn: …" line (showDatums, mitcad#3322).
  QString m_loggedOriginPlace;
  // The last "Origins drawn by their eyes: …" line (showDatums,
  // mitcad#6001).
  QString m_loggedEyeOrigins;
  // The occurrence the view draws and picks the origin's planes, axes and
  // point at (mitcad#3322, browser/ComponentOrigin): the active component's
  // first occurrence, where its sketches are shown; empty while the root
  // is active. originPlace(): where it places the component's origin, the
  // design's origin for none.
  QString originOccurrence() const;
  gp_Pnt originPlace() const;
  // Where the shown bodies are in the window, for UI tests (when changed).
  void logBodyPlaces();
  // The sketch entities' places again when the camera or the view has moved
  // since they were logged for the active input (mitcad#7356).
  void logMovedSketchEntityPlaces();
  // Whether an instance of a body is shown while something is isolated.
  bool isIsolated(const QString& body, const QString& occurrence) const;
  // Where an occurrence path places what is in it; null for the root.
  TopLoc_Location placementOf(const QString& occurrence) const;
  // Reads those places from the snapshot (each refresh; Edit Sketch, once
  // the timeline is rolled back, mitcad#6125).
  void readPlacements();
  // The occurrence that places a sketch or datum of a component (its
  // component's first; the sketch being edited, sketch mode's; a finished
  // sketch where it was made, inside the isolation, mitcad#4455:
  // sketch_place::drawnAt), or empty: the root's.
  QString placingOccurrence(const QString& feature) const;
  // Where a sketch was made, best first (mitcad#4455, mitcad#4478,
  // sketch_place::madeAt): its links' target (the occurrence its component
  // is seen at), then the place saved with the design.
  QStringList sketchMadeAt(const QString& uid) const;
  // Finish Sketch (mitcad#4478): saves where sketch mode showed a sketch
  // without links of a component placed several times with the design
  // (set_sketch_place, sketch_place::placeToKeep), before the edit's steps
  // are merged into one.
  void keepSketchPlace(const QString& uid);
  // Whether the view draws a component's sketch at its placing occurrence
  // (mitcad#4455, sketch_place::drawnHere): shown by the eyes and kept by
  // the isolation; always the root's.
  bool sketchDrawnAt(const QString& occurrence) const;
  // The occurrence sketch mode shows a sketch at (mitcad#505): its plane
  // link's target (the frame of another component's plane is found in the
  // coordinates seen there), else `picked` when that is an occurrence of
  // the sketch's component (where its face was picked), else where it is
  // drawn when finished (mitcad#4455: where it was made, inside the
  // isolation, else the component's first shown occurrence); empty for the
  // root.
  QString sketchEditOccurrence(const QString& uid, const QString& picked) const;
  // The face a sketch lies on, placed where its link's source (another
  // component's face) or the sketch's own occurrence shows it, for the turn
  // to the sketch plane (mitcad#772); null for a sketch on a plane.
  TopoDS_Shape sketchFace(const QString& uid) const;
  gp_Trsf sketchPlacement(const QString& uid) const override;
  QString sketchOccurrence(const QString& uid) const override;
  // The Dimension tool's body geometry out of the plane off the UI thread
  // (mitcad#1656, DocumentSession::queryAsync).
  bool modelReadableNow() override;
  bool queryInBackground(const QJsonObject& query, const BackgroundRead& read, QObject* context,
                         const BackgroundDone& done) override;
  // One the sketch waits for, the window's events running (mitcad#7744; MainWindowJobs.cpp).
  bool queryKeepingWindow(const QString& label, const QString& stage, const QJsonObject& query,
                          const BackgroundRead& read) override;

  // Dragging components the joints move (mitcad#55, MainWindowJoints.cpp):
  // the `joint_drag` query per pointer move shows where the occurrences go,
  // `drag_occurrence` on release keeps it, one undo step.
  void setUpOccurrenceDrag();
  // What a left drag that starts on `item` does (mitcad#150), so that the
  // hover's hint and the refusal agree: Drag moves `path`, the innermost
  // occurrence of the item's path whose parent component has joints and
  // whose unit can move (`text`: "Drag to move Pin:1 (Joint1: rz)");
  // Refuse says why not in `text` (grounded, held fixed by its joints, no
  // joints, a body of the root, a command open, read-only); Select (a
  // window selection) in a design without components, and in a command or
  // sketch on what could not be dragged anyway.
  struct DragAnswer {
    OccurrenceDragStart start = OccurrenceDragStart::Select;
    QString path;
    // An unjoined occurrence whose Assembly Pose is on (mitcad#3494): the
    // drag poses it for the session (`pose_occurrences`), no joint moves it.
    bool pose = false;
    QString text;
    // A joint drag in Play or a read-only window (mitcad#5279): shown
    // moved along the joints, kept on release, never written.
    bool viewOnly = false;
    // The hover's hint where the drag selects with a window instead
    // (mitcad#5279: posing at the Mode Joints).
    QString note;
    // Several selected components dragged together (mitcad#5418): the
    // occurrences the drag poses by the same translation (`path` the
    // grabbed one's among them); empty for one component's drag.
    QStringList group;
  };
  DragAnswer dragAnswer(const SelectionItem& item) const;
  // dragAnswer for a drag that starts on a body of one of several selected
  // components (rows of the Browser, picks in the view; mitcad#5418): all
  // of them posed for the session by the same translation, each as its own
  // drag would pose it (an occurrence no joint holds, or the free
  // subassembly it moves with); when one of them would not be posed so
  // (joints or constraints hold it, grounded, a pattern places it, part of
  // a linked design), the drag is refused and the status bar says which
  // and why. With one component selected, or a body outside the selected
  // ones, dragAnswer's own.
  DragAnswer selectionDragAnswer(const SelectionItem& item) const;
  // The pointer over `item` in the view: the hint when a drag would move
  // it. The pointer stays the picking one until a drag starts (mitcad#7378).
  void showDragHint(const SelectionItem& item);
  void occurrenceDragStarted(const SelectionItem& item, const gp_Pnt& grabbed);
  void occurrenceDragged(const OccurrencePointer& pointer);
  void occurrenceDragFinished(const OccurrencePointer& pointer, bool cancelled);
  // Animate Joint: the joint selected in the timeline that has free
  // motions, else the newest one; Animate Joint while one plays stops it.
  void animateSelectedJoint();
  // A joint's first motion, back and forth until stopped (mitcad#1790), or
  // `once` (scripts: an agent's ui_command).
  void startJointAnimation(const QString& uid, const QString& occurrence, bool once);
  // The animation's clock ticked: the frame due now shown (those behind it
  // skipped), from its joint solver placements or previewed.
  void animationFrame();
  void scheduleAnimationFrame(qint64 wait);
  // Why the animation stops now (another command, the selection, an edit,
  // the panel's inputs); empty while it goes on.
  QString animationStops() const;
  // A back-and-forth pass ended at `value` (`why`: a contact).
  void animationPassEnded(double value, const QString& why);
  void stopAnimation(const QString& why);

  // Selection outside commands.
  void onPicked(const Selection& items, Qt::KeyboardModifiers modifiers, bool window, quint64 click = 0);
  void updateIdleView();
  // Its two parts (mitcad#981): the view's highlights alone where only they
  // change (the print bed face shown while a face's context menu is open),
  // and the card's text.
  void updateIdleHighlights();
  void updateIdleCard();
  // Runs `reads`, which only read the model and turn no event loop, with
  // each query of theirs answered once (m_queryMemo; an outer memo is used
  // as it is and kept): the timeline's tooltips (mitcad#6088).
  void readTogether(const std::function<void()>& reads);
  // What sketch `uid` lies on (mitcad#4296, sketchPlaneText): read from its
  // definition when first asked after a change of the design and kept
  // (m_sketchPlaneTexts); empty for a 3D sketch or another feature. While
  // the model computes, the line known before the change
  // (m_lastSketchPlaneTexts), so the Sketch Palette's line does not blink
  // away and back. Its rich text line, in the warning colour when the
  // plane or face is gone.
  SketchPlaneText sketchPlaneLine(const QString& uid);
  // After a change of the design or of the origin planes' names: the lines
  // read again when next asked, the old ones kept for while it computes.
  void forgetSketchPlaneTexts();
  QString sketchPlaneHtml(const SketchPlaneText& plane) const;
  // Preferences › Display's Selection color and Selected line width changed
  // (mitcad#1803, view/SelectionLook.hpp): the view's highlights, the idle
  // selection in the new colour and sketch mode's overlay drawn anew.
  void applySelectionLook();
  // The card's block for a selected profile, sketch curve, point,
  // constraint or dimension (mitcad#1741, sketchItemCard): its kind and
  // sketch in words and what it measures, from the sketch query (asked once
  // per sketch and selection, m_idleMeasurements).
  QString sketchItemBlock(const SelectionItem& item);
  // The selection card's values (mitcad#4624), each asked once per
  // selection and change of the design (m_idleMeasurements, as the
  // card's measurements): the `sketch` query's answer for sketch `uid`
  // (empty for another feature or when it could not be asked); what a
  // profile or sketch curve measures (sketchItemCard's `measured`); a
  // face's, edge's or body's `measure` answer at its occurrence and in
  // the shown explode (none when it could not be measured); and the bodies
  // that a body or component pick places, from the `properties` query: a
  // body at the placement it was picked through, a component's bodies in
  // the occurrence it was picked through, each with the material in effect
  // there (none when they could not be read).
  // Read off the UI thread (mitcad#4944, m_cardReads): a value not read yet
  // is asked once the card is built and given as none for now, with
  // `pending` (when given) set true; the card is built again when it comes.
  QJsonObject idleSketchAnswer(const QString& uid, bool* pending = nullptr);
  QJsonObject sketchItemMeasured(const SelectionItem& item, bool* pending = nullptr);
  std::optional<QJsonObject> idleMeasureAnswer(const SelectionItem& item, bool* pending = nullptr);
  std::optional<QVector<QPair<QString, PlacedBodyValues>>> idlePlacedBodies(const SelectionItem& item,
                                                                            bool* pending = nullptr);
  // The answer text of the card's read `request` kept under `key` (empty:
  // the model refused it), or none while it is still to come: then the read
  // is wanted and its batch started once the card is built
  // (startCardReads, on the model's worker).
  std::optional<QString> cardRead(const QString& key, const QJsonObject& request);
  void scheduleCardReads();
  void startCardReads();
  // A new selection or a changed design: the card's answers go, a batch
  // still reading for the old one is asked to stop.
  void clearCardReads();
  // A measurement block's lines still to come (mitcad#4944): `count` lines'
  // room, the first saying Measuring… once the busy mark shows.
  // `say` false: the room alone (the block says Measuring… already).
  QString pendingCardLines(int count, bool say = true) const;
  // Whether one of the two picks lies on a sheet shown as its Flat Pattern
  // (mitcad#6968): the card then has no values between them, as Measure
  // measures none. None while the sheets are still being read (cardRead).
  std::optional<bool> pairShownFlat();
  // A mass in kg as the design shows masses (the properties answers' units
  // and decimals, kept from the last one read).
  QString idleMassText(double kilograms) const;
  // The selection card's totals of every eligible pick (mitcad#4624,
  // SelectionTotals): rich-text lines, none with totals hidden or fewer
  // than two compatible picks.
  // `pending` set true while a value is still to come (one line's room).
  QStringList idleTotalLines(bool* pending = nullptr);
  // The selection card's Create row (mitcad#619, MainWindowSelectionCreate.cpp):
  // the CREATE commands that fit the selection, Extrude first; none on the
  // Make tab, where the Make section takes its place (mitcad#1178).
  void updateSelectionCreate();
  // The card's Component row under it (mitcad#4355): Copy, Move/Copy,
  // Material, Ground or Unground and Selectable for the selected placed
  // components, each for the whole selection as the components' context
  // menus do; updateSelectionComponent shows it (from
  // updateSelectionCreate; true when it changed), selectionComponentChosen
  // runs a button's.
  bool updateSelectionComponent(bool shown);
  void selectionComponentChosen(const QString& id);
  // Where the buttons of the card's two rows are, for the UI tests:
  // "Selection card create Extrude at x,y", "Selection card component Copy
  // at x,y", each when its place is another than the one logged last.
  // updateSelectionCreate logs them all 300 ms after a new selection or new
  // buttons; watchSelectionCardButtons logs those that move later: the area
  // and the volume read off the UI thread make the card higher, and the rows
  // go down with it (mitcad#7271).
  void logSelectionCardButtons();
  void watchSelectionCardButtons();
  // The rows with their names in the log.
  std::array<std::pair<const char*, const SelectionCreatePanel*>, 2> selectionCardRows() const;
  // The selection card's sections against the card, for the UI tests
  // (mitcad#1178): "Selection card section Make: <left>..<right> of card
  // <left>..<right>, visible to <right>" (", scrolled" with the page's
  // scroll bar shown), in the main window's coordinates.
  void logSelectionCardSections();
  // Where each of the card's row buttons is, for UI tests, once the card
  // has laid it out (300 ms on, TestSync): "Selection card component Copy
  // at x,y", then the labels and the sections. From updateSelectionCreate,
  // and with buttonsOnly from updateIdleCard when the measurements or
  // totals read off the UI thread came in and moved the rows (mitcad#5991):
  // only the buttons' places then, so that a test that switched the tab in
  // the 300 ms finds no section line it did not cause.
  void logSelectionCardPlaces(bool buttonsOnly = false);
  SelectFilter idleFilter() const;
  void showContextMenu(const QPoint& globalPosition, const SelectionItem& item);
  // The menu outside sketches and commands (mitcad#494,
  // MainWindowContextMenu.cpp): the commands that fit the selection in
  // Solid, BUILD and Construct, Delete and Hide; `entries` gets what it
  // adds, as the log shows it. `picked` is the right-clicked item, which
  // Look At looks at (mitcad#1212).
  void fillModelContextMenu(QMenu& menu, QStringList& entries, const SelectionItem& picked = SelectionItem());
  // Delete Member and Delete Spacing Set of the menu: build_remove of the
  // BUILD parts (components) given, or of their sets, one undo step.
  void deleteBuildParts(const QStringList& components, bool sets);
  bool keepSelected(const SelectionItem& item) const;
  // While a SketchShapeBatch lives (a loop over many selected items, which
  // changes no model), itemShape reads each sketch's entities once and
  // takes their shapes from here (mitcad#670): a window round 100 circles
  // otherwise solved and drew the whole sketch once per item, seconds.
  struct SketchShapeBatch;
  mutable std::optional<QHash<QString, QHash<QString, TopoDS_Shape>>> m_sketchShapes;
  // While a SketchQueryMemo lives (the part of a refresh that reads the
  // sketches: those shown, sketch mode's own, the selection kept), the
  // `sketch` query of each sketch is asked once and its answer shared
  // (mitcad#679): one edit step read the edited sketch three times.
  struct SketchQueryMemo;
  mutable std::optional<QHash<QString, QJsonValue>> m_sketchQueries;
  // The joint highlight (mitcad#523, MainWindowJointHighlight.cpp): the
  // `joints` query's entry of a joint, as-built joint or constraint set
  // (empty for other features); the highlights of the selected joints and
  // of the joint row under the pointer (lighter), logged when they change;
  // the selection card's text of a selected joint (empty for other items).
  QJsonObject jointEntry(const QString& uid) const;
  void addJointHighlights(std::vector<HighlightDisplay>& highlights);
  QString jointCardBlock(const SelectionItem& item) const;
  // One joint's highlights (`preview`: the hover's, lighter, nothing it
  // takes clicks on); its log lines go to `lines`.
  void appendJointHighlight(const JointHighlight& joint, bool preview, std::vector<HighlightDisplay>& highlights,
                            QStringList& lines) const;
  // Joints drawn by their eyes (mitcad#4351, MainWindowJointHighlight.cpp):
  // the frames of every joint whose eye or Joints folder is on, as the
  // highlight's triads, in each occurrence that places its component, as
  // datums a click selects the joint by; the view's pointer on one marks
  // its Browser row (viewHoveredJoint). The triads' length as the
  // highlight's, from the joined occurrences' box.
  void appendDrawnJoints(std::vector<DatumDisplay>& datums);
  double jointTriadSize(const JointHighlight& joint) const;
  // A mount drawn by its joint (mountJointGeometry, mitcad#7935): the lines
  // of the joint's frame at the mounted component, so long that they come out
  // of it: across it on the face it rests on, and out of that face through
  // it. Null when the joint or an occurrence is gone.
  TopoDS_Shape mountJointShape(const SelectionItem& item) const;
  void viewHoveredJoint(const SelectionItem& item);
  // For UI tests (MITCAD_LOG_PICKS, logDatumPlaces): where a click or the
  // pointer takes each drawn joint's frame, "Drawn joint Joint1 frame b at
  // x,y" (" in O1" before " at" for one placed by an occurrence), on its Z
  // line clear of other items when it can.
  QStringList drawnJointPlaces() const;
  struct DrawnJointFrame {
    QString uid;
    QString name;
    QString key;        // the side: a, b, origin
    QString occurrence; // the placing occurrence, "" in the root
    gp_Pnt origin;      // in the design
    gp_Pnt zEnd;        // the end of its Z line
  };
  std::vector<DrawnJointFrame> m_drawnJointFrames;
  // Move Face in the selection (mitcad#531, MainWindowMoveFace.cpp): the
  // selection card's block naming it (empty for other items). The faces it
  // moved are the model's `feature_faces` (itemShape, mitcad#5754).
  QString moveFaceCard(const SelectionItem& item) const;
  // Feature inputs where they were (mitcad#957, MainWindowFeatureInputs.cpp):
  // a selected or hovered feature's picked edges as lines, from the
  // polylines its build kept (`feature_inputs`, no geometry computed),
  // placed in the item's occurrence; null when it kept none. `edges` gets
  // how many.
  TopoDS_Shape featureInputLines(const SelectionItem& item, int* edges = nullptr) const;
  // The highlights of a notice's places alone (mitcad#1327,
  // noticeHighlights), and of the geometry `feature` uses, as the
  // `dependencies` query lists it (mitcad#7005, showUsedGeometry).
  std::vector<HighlightDisplay> noticePlaceHighlights() const;
  std::vector<HighlightDisplay> usedGeometryHighlights(const QString& feature, const QJsonArray& geometry);

  // Sketches: Create Sketch picks the plane, then sketch mode until Finish
  // Sketch. Editing a sketch rolls the timeline back to it.
  void startSketch();
  // Whether a sketch can be made in the active component now; says why not.
  bool sketchMayStart();
  // sketch.create with these fields (the plane, where it was picked).
  void createSketch(const QJsonObject& fields);
  // Runs `request` (sketch.create, sketch3d.create); the new sketch's uid,
  // or none: refused, or its plane not found, then taken back with the
  // reason shown.
  QString makeSketch(const QJsonObject& request, QJsonObject* made = nullptr);
  // Design policy (mitcad#220): reads whose faces and planes sketches of
  // the active component may lie on (the model's sketch_supports) and
  // why the active component refuses sketches (empty when it does not).
  bool offerAssemblyModeling(const QString& setting);
  QString refreshSketchSupports();
  // Why a sketch cannot be made on this plane or face; empty when it can.
  QString sketchSupportRefusal(const SelectionItem& item) const;
  // Create Sketch on a plane or face it takes (mitcad#960,
  // MainWindowActivate.cpp): another component's asks first whether to
  // activate that component (askToActivatePicked), then the sketch is made
  // on the same pick (createSketch).
  // With `origin`, the sketch's origin chosen on its plane (mitcad#3204,
  // sketch/SketchOrigin.hpp): a point's reference or "face_center". The
  // item is a copy: activating rebuilds the selection.
  void createSketchOnPick(SelectionItem item, const QJsonValue& origin = QJsonValue());
  // Create Sketch at Face Center (mitcad#3204): a sketch on the selected
  // planar face, its origin at the face's center.
  void startSketchAtFaceCenter();
  // The question for a pick of Create Sketch or a Construct command: asked
  // when the item is geometry of a component other than the active one and
  // the preference asks (browser/ActivateQuestion.hpp), not while an
  // agent's request picks (MCP). `refused`: the design policy's reason the
  // pick is refused (no question then). `made`: what the command makes, as
  // the question names it ("sketch", "plane", "axis", "point"; madeBy).
  // Activated, the component is, as one undo step of its own; true then.
  bool askToActivatePicked(const SelectionItem& item, const QString& refused, const QString& made);
  // A feature that changes the bodies it picks (mitcad#1634,
  // browser/ActivateOnPick.hpp): the first pick of another component's body
  // activates that component, without a question, as one undo step outside
  // the panel's undo range (CommandSession::runActivation), and the panel
  // shows where the feature goes. Never for an agent's request (MCP), nor
  // for picks of the active component's or a third component's bodies made
  // before. The pick an input of one item holds is not one of them: the
  // new pick replaces it (mitcad#1743: a hole moved from one component's
  // face to another's goes into the other). True when it activated.
  bool activateForPick(const CommandDef& def, const InputDef& input, const SelectionItem& item);
  // Joint, As-Built Joint, Rigid Group and Constraint Set
  // (mitcad#1856, MainWindowJointHolder.cpp): a pick after which the picks
  // lie under another component than the active one (the model's
  // `joint_holder` query) asks, by the preference (browser/
  // JointHolderQuestion.hpp), whether to make the feature in the lowest
  // component that holds them all; the answer goes into the panel's
  // hidden input "holder" (or "kept" when declined), the active component
  // staying active. Not while an agent's request picks (MCP), unless the
  // preference makes it without asking. True for those commands.
  bool holderPickComing(const CommandDef& def, const InputDef& input, const SelectionItem& item);
  // The same for the selection such a command opens with (mitcad#1864):
  // called once its picks are in the inputs, before the panel is made, so
  // that the first preview is computed in the component chosen. Returns
  // the notice to show once the panel is there (empty for none).
  QString holderForPreselection(CommandSession& session);
  // Both: the `joint_holder` query for the picks' occurrence paths, then
  // the preference or the question; the answer goes into the session's
  // hidden inputs. True when the panel's notice changes to `notice`
  // (empty: taken away).
  bool decideJointHolder(CommandSession& session, const QJsonArray& paths, QString& notice);
  // A holder this design cannot change (mitcad#4005): the question's
  // Flexible or Edit in Place offer asked and taken (Flexible as steps
  // outside the panel's undo range, Edit in Place once the panel ended);
  // the feature stays in the active component. `held` is the panel's
  // "holder" before; as decideJointHolder.
  bool answerLinkedHolder(CommandSession& session, const JointHolderQuestion& question, const QString& name,
                          const QString& held, QString& notice);
  // The same for the selection made before such a command: all of its body
  // picks of one other component activate that component before the panel
  // opens (its own undo step); the notice to show once the panel is there,
  // empty when nothing was activated.
  QString activateForPreselection(const CommandDef& def, const Selection& preselection);
  // The command that follows an analysis' OK (CommandDef::opensNext,
  // mitcad#8108), once the model is idle: its component activated (its own
  // undo step), its panel started from the definition. Nothing when another
  // command started meanwhile.
  void openNextCommand(const CommandDef::Next& next);
  // That definition while startFeatureCommand starts its panel.
  QJsonObject m_startDefinition;
  // An agent's picks (mcpSelect) ask nothing.
  bool m_mcpPicking = false;
  // Create Sketch's plane pick (MainWindowVisibility.cpp): with
  // MITCAD_LOG_PICKS the faces a click picks, logged again after a light
  // bulb changed what is shown (mitcad#295).
  void logSketchPicks();
  // While Create Sketch waits for a plane (mitcad#474): the text of the
  // view's banner and of the MCP's hint, the banner shown while the mode
  // lasts (and the view's pick order for the origin planes put back when it
  // ends, mitcad#844), and why a face or plane picked cannot
  // take the sketch (a face that is not planar, or what the design policy
  // leaves out), shown and logged as "Create Sketch: refused pick ...".
  QString pickPlaneText() const;
  void updateModeBanner();
  // The banner's text now, empty for none: the plane pick's, a 3D sketch's,
  // the block's that is edited in place (mitcad#6569) or an annotation's.
  QString modeBannerText() const;
  // While a sketch block is edited in place (mitcad#6569): the banner names
  // it, and the toolbar's Finish Sketch group has Finish Block and Cancel
  // Block (Ribbon::setDuring).
  void updateBlockEdit();
  void refusePlanePick(const SelectionItem& item);
  ModeBanner* m_modeBanner = nullptr;
  // The occurrence paths ("O1/O4", "" the root) whose geometry the active
  // component's sketches may not lie on, with the reason.
  QHash<QString, QString> m_sketchDenied;
  // The names of the owners of those paths.
  QStringList m_sketchDeniedOwners;
  // A feature's error at the marker; empty when it did not fail.
  QString featureError(const QString& uid) const;
  // `picked`: the occurrence path a new sketch's plane was picked at.
  // `prepared`: the sketch read and loaded already (editSketch).
  void enterSketch(const QString& uid, bool existing, const QString& picked = QString(),
                   sketch::PreparedSketch* prepared = nullptr);
  void editSketch(const QString& uid);
  // The 2D sketch just entered framed as Fit frames the view, then zoomed by
  // Fit zoom, once its layout is ready (Preferences › Sketch › Apply Fit on
  // sketch edit, mitcad#3214, and on sketch creation, mitcad#8197); nothing
  // when it was left or converted by then. `opened` starts the log's line.
  void fitOpenedSketchLater(const QString& uid, const QString& opened);
  // Edit Sketch's entry on a dense drawing (mitcad#6364,
  // MainWindowSketchEntry.cpp): the sketch read and loaded on the worker,
  // nothing changed yet (false: canceled; read again, what the model
  // answers alike is kept); the progress dialog shown for a dense one; the
  // word on an entry canceled before sketch mode; and after the entry the
  // dialog kept until the first frame, a Cancel meanwhile taking the entry
  // back with the selection `selected`.
  static QString sketchEntryJob();
  // `asItIs`: the timeline marker stays where it is, so that a dense
  // sketch's answer the last refresh read is taken (mitcad#6489).
  bool prepareSketch(const QString& uid, sketch::PreparedSketch& prepared, bool asItIs = false);
  void showSketchEntryProgress(const sketch::PreparedSketch& prepared);
  void noteSketchEntryCancelled(const QString& uid, const QString& name);
  void endSketchEntryAtFrame(const QString& uid, const Selection& selected);
  void finishSketchEntry(const QString& uid, const Selection& selected);
  // False when sketch mode stays: the timeline's roll-forward after an
  // edit was cancelled (P7), or the block edited in a sketch of its own was
  // refused (mitcad#6911).
  bool finishSketch();
  // Cancel Sketch (mitcad#2225, MainWindowSketchCancel.cpp): the running
  // tool stopped without committing what it has pending, every step made
  // since the sketch was entered merged into one and undone (a rolled-back
  // timeline marker's move with them, so the marker returns; a new
  // sketch's creation too), and sketch mode left; Redo brings the edit
  // back. A block edited in its own sketch is cancelled as Cancel Block
  // cancels it. False when the sketch stays open (the undo was refused).
  bool cancelSketch();
  // The steps made in the sketch since it was entered as one undo step
  // (mitcad#2225): a new sketch's merged into its creation (under the
  // creation's label, m_sketchCreation), an edited one's as "Edit <name>".
  // Nothing when no step was made. The timeline marker's own roll-forward
  // stays finishSketch's.
  void mergeSketchSteps(const QString& name);
  // The undo label of `uid`'s creation when it is the last undo step, else
  // empty (m_sketchCreation).
  QString sketchCreationStep(const QString& uid) const;
  // The Redo button of Cancel Sketch's message (mitcad#4622,
  // MainWindowSketchCancel.cpp): offered while the canceled edit, the step
  // `label` names, is the design's next Redo, told by the revision Redo
  // brings back (the `document` query's `redo_revision`), not by its label
  // alone. The design (m_mcpDocumentId) and that revision are checked again
  // when it is pressed; once they no longer match (another edit, an undo
  // further back, Redo from elsewhere, another design) the message and its
  // button go (followCanceledSketchRedo, from refreshScene).
  struct CanceledSketchRedo {
    QString design;      // m_mcpDocumentId when the sketch was canceled
    qint64 revision = -1; // the revision Redo brings back; -1: none offered
    QString label;       // the step's label (Edit Sketch1, Add Sketch2)
    QString text;        // the message with the button
    QString tooltip;     // its button's, which tells the Docked status bar's button is this one
  };
  CanceledSketchRedo m_canceledSketchRedo;
  // Shows `message` with Redo when the step `label` is the next Redo; false
  // (nothing shown) otherwise.
  bool offerCanceledSketchRedo(const QString& message, const QString& label);
  bool canceledSketchRedoAvailable(const CanceledSketchRedo& offered) const;
  void redoCanceledSketch();
  void followCanceledSketchRedo();
  void leaveSketchMode();
  // Esc in a sketch with nothing else to cancel, while the preference
  // "Esc leaves an unchanged sketch" is on (mitcad#1623): a sketch
  // nothing was changed in since it was entered is left as Finish Sketch
  // leaves it (a new one, still empty, taken back with it); a changed one
  // stays, and the status line says how to leave it, once.
  void escapeSketch();
  // The document's revision (`document` query): the same while nothing
  // changes the design.
  qint64 documentRevision() const;
  // A feature command started from sketch mode (Extrude: E) shows what it
  // works on (mitcad#1227): the sketch `uid` just left and the body it lies
  // on, inside the view's free area once the command's card is placed
  // (OcctViewer::showInFreeArea, logged "View for Extrude from the sketch:
  // …").
  void showSketchLeft(const QString& uid, const QString& command);
  bool sketchExists(const QString& uid) const;
  // The sketch an item belongs to (profiles, sketch curves and points).
  static QString sketchOf(const SelectionItem& item);

  // 3D sketches (mitcad#1524, MainWindowSketch3d.cpp). Create Sketch asks
  // for the kind before the plane: 2D (the default) or 3D, on the row the
  // command card shows while it waits for the plane (also Create 3D
  // Sketch, which starts it with 3D chosen). A 3D sketch is edited in
  // sketch mode with its own controller: the planar one (m_sketch) stays
  // inactive, the view shows the sketch's points and curves in space, the
  // 3D Sketch Palette its status, and the planar tools are disabled saying
  // why. Finish Sketch, undo and a rolled-back timeline work as for a
  // planar sketch.
  void setUpSketch3d();
  void setSketchKind(bool spatial);
  void showSketchKindRow(bool shown);
  void createSpatialSketch(const QJsonObject& fields);
  void enterSketch3d(const QString& uid, bool existing, const QString& picked = QString());
  // Whether a feature is a 3D sketch (also the one just created, before the
  // snapshot has it).
  bool isSpatialSketch(const QString& uid) const;
  // The sketch being edited, of either kind; empty when none.
  QString editingSketchUid() const;
  QString editingSketchName() const;
  bool editingSketchEmpty() const;
  // A sketch's points and curves for the view, of either kind (the
  // `sketch` or `sketch3d` query). A 2D sketch's with a `cache` keep the
  // shapes of the entities that did not change since it was filled
  // (mitcad#4813).
  std::vector<SketchEntityDisplay> sketchDisplay(const QString& uid, SketchShapeCache* cache = nullptr) const;
  // Why a command is not available while a 3D sketch is edited; empty when
  // it is (Finish Sketch, the view's and the window's commands).
  QString sketch3dRefusal(const CommandDef& def) const;
  // An agent's command in the edited 3D sketch: its sketch3d commands,
  // edit_feature of it, undo and redo (MainWindowMcp.cpp's mcpSketchStep).
  bool mcpSketch3dStep(const QJsonObject& request, QJsonObject* answer, QString& reason);
  // Delete in a 3D sketch: its selected points and curves
  // (`sketch3d.remove`), one undo step; a point that curves still use
  // waits for Delete with Dependents in the palette (mitcad#1526).
  void deleteSketch3dSelection();
  // The SKETCH tab's Coincident, Tangent, Equal, Fix, Midpoint and Sketch
  // Dimension on an edited 3D sketch's selection (mitcad#1526); false for
  // another command or outside a 3D sketch.
  bool runSketch3dEdit(const QString& id);
  // The 3D panel the SKETCH tab's Mirror, Rectangular Pattern, Circular
  // Pattern (mitcad#4707) or Move/Copy (mitcad#6144) opens in an edited 3D
  // sketch; none for another command or outside a 3D sketch.
  const CommandDef* sketch3dPatternCommand(const QString& id) const;
  // The Edit Pattern panel of the Mirror or pattern a point or curve of the
  // edited 3D sketch is an original or a copy of (mitcad#5038); none for
  // another item or outside a 3D sketch.
  const CommandDef* sketch3dPatternEdit(const SelectionItem& item) const;
  // The SKETCH tab's Copy, Cut and Paste in an edited 3D sketch
  // (mitcad#1661, Sketch3dController's); false for another command.
  bool runSketch3dClipboard(const QString& id);
  // The 3D sketch manipulator's keys as commands of their own (mitcad#1661):
  // Tab, Shift+Tab and Up Arrow by default, changed in Keyboard Shortcuts
  // (Sketch); enabled while a drawing tool other than Fillet is active.
  void registerSketch3dKeys();
  // The 3D Curves menus of Solid › Create › Curves and Surface › Curves
  // (mitcad#7918, MainWindowSketch3dCurves.cpp): a command per curve, named
  // as the sketch tool it starts (CommandDef::startsSketchTool).
  // startSketchCurve runs one: Create 3D Sketch on the selection, or
  // waiting for a plane with the curve kept (m_sketchCurve); Line at once
  // on the active component's own XY plane, whatever is selected, because
  // it is drawn between any two places (mitcad#8106);
  // drawSketchCurve, once the sketch is made (createSketchOnPick), starts
  // the tool. leaveUndrawnSketchCurve is Esc's: with the tool ended and
  // nothing drawn the new sketch is taken back; false when there is
  // something to keep or the sketch was not opened from the menus.
  // sketchCurveName is the waiting curve's name, else empty.
  void registerSketchCurveCommands();
  void startSketchCurve(const QString& id);
  void drawSketchCurve();
  bool leaveUndrawnSketchCurve();
  QString sketchCurveName() const;
  // Multiple Viewports of a 3D sketch (mitcad#7663, MainWindowViewPanes.cpp,
  // view/ViewPanes.hpp): the area the view stands in, View › Multiple
  // Viewports and Next Viewport, and the four panes opened or closed.
  void setUpViewPanes();
  void registerViewPaneCommands();
  void syncViewPaneCommands();
  void setMultipleViewports(bool on);
  // One of them pressed: a field with the keyboard keeps the key (Tab and
  // Shift+Tab move between fields); otherwise the controller switches.
  void runSketch3dKey(const QString& id);
  // Where a click picks each point and curve of the edited 3D sketch, for
  // UI tests ("3D sketch entity F3/c5 at x,y"), when they moved.
  void logSketch3dEntities();
  QString m_loggedSketch3dEntities;
  // The open 2D sketch turned into a 3D sketch in place (mitcad#1544: the
  // Sketch Palette's 3D Sketch box, the Browser's Convert to 3D Sketch):
  // `sketch3d.convert`, one undo step within the sketch's edit, and the 3D
  // editor takes the sketch (the spatial tool set, the manipulator at the
  // origin on XY). Refused while a tool has pending input; a refusal names
  // the features in the way. Answers with what the 3D sketch does not keep
  // (mitcad#6467), which it also shows.
  QJsonArray convertOpenSketchTo3d();
  // The open 3D sketch turned back into a 2D sketch in place (mitcad#1550:
  // the 3D Sketch Palette's box unchecked, the Browser's Convert to 2D
  // Sketch): `sketch3d.convert_to_2d`, one undo step within the sketch's
  // edit, and the 2D editor takes the sketch. Refused while a tool is
  // active; a refusal names what lies out of the plane.
  void convertOpenSketchTo2d();
  // After Undo or Redo in sketch mode: the editor of the sketch's kind
  // now (an undone conversion back in the 2D editor, a redone one in the
  // 3D editor), within the same sketch edit.
  void followSketchKind();
  // Opens the edited sketch's other editor, keeping the sketch edit (its
  // undo depth, rolled-back marker and occurrence).
  void switchSketchEditor(bool spatial);

  // Flex items edited directly in the view (mitcad#1713,
  // MainWindowFlexEdit.cpp, flex/FlexEditController.hpp): while exactly one
  // Flex item is selected outside a command and a sketch, its nodes are
  // handles over the view. updateFlexEdit() shows or hides them for the
  // selection (updateIdleView); Esc and Delete go to them first.
  void setUpFlexEdit();
  void updateFlexEdit();
  // The one Flex item the selection is of (its row, its body, or faces,
  // edges and vertices of its body); empty for anything else.
  QString selectedFlexItem() const;
  // The Flex item a view item is of (its body, a face, an edge or a vertex
  // of it), when it is one before the marker; empty otherwise.
  QString flexItemOf(const SelectionItem& item) const;
  // A click of the view in Idle (onPicked): true when it was the second
  // click of a double-click on one item with no modifier, which opened the
  // edit of the feature that made it: a Flex item's edit session (any of
  // its body, faces, edges, vertices; owner 14.11.2026: a single click
  // only selects it), any other feature's where the context menu's Edit
  // <feature> offers it (editableFeatureOf, mitcad#4143: a face, a body, a
  // construction item). False otherwise: the click selects.
  // With Shift held on both clicks (mitcad#5089) a face's or a body's
  // double-click opens the sketch of the feature that made it instead
  // (openSketchOfItem); a feature that uses no sketch opens nothing and the
  // second click selects as a Shift+click.
  bool featureDoubleClicked(const Selection& items, Qt::KeyboardModifiers modifiers, quint64 click);
  // The sketches the feature that made a face or a body uses (mitcad#5089:
  // DocumentSnapshot::Feature::sketches, in timeline order, those in the
  // design); empty for any other item or a feature that uses none. The one
  // rule of Shift+double-click and of the context menu's Edit Sketch on a
  // face or a body.
  QStringList sketchesOfItem(const SelectionItem& item) const;
  // A sketch's name as the Browser shows it.
  QString sketchNameOf(const QString& sketch) const;
  // Opens one of `sketches` (sketchesOfItem of an item `feature` made) in
  // sketch mode: one at once, several by a menu of their names at the
  // click's place.
  void openSketchOfItem(const QString& feature, const QStringList& sketches);
  // The edit session's preview was drawn: the handles read it again.
  void flexSessionPreviewShown();
  QString m_editClickUid;     // the feature the last click's item was made by
  quint64 m_editClickNumber = 0;
  // editFeature(uid) opened by the double-click (featureDoubleClicked): the
  // click's place and the view as it was then are kept for the session it
  // starts (editClickDistance, mitcad#4637: Fillet's and Chamfer's handles
  // on the set's edge nearest the click), and for no other session.
  void editFeatureAtClick(const QString& uid);
  struct EditClick;
  std::shared_ptr<const EditClick> m_editClick;
  QPointer<CommandSession> m_editClickSession;
  bool m_editClickStarting = false; // while editFeature starts the session
  flex::FlexEditController* m_flexEdit = nullptr;

  // Let It Hang (mitcad#1713, MainWindowGravity.cpp,
  // commands/GravityCommands.cpp, gravity/GravityController.hpp): a panel
  // with the direction of gravity, the length, the damping and the end
  // pins; the Flex item hangs in the view while it is open, is dragged and
  // settles; OK keeps its shape (with the panel's direction changes, one
  // undo step), Cancel puts it back. updateGravity() puts it back when
  // another command or a sketch starts (updateIdleView).
  void setUpGravity();
  void registerGravityCommands();
  void updateGravity();
  gravity::GravityController* m_gravity = nullptr;
  // The undo depth when the Let It Hang panel opened (-1 while it is not
  // open): its direction changes are merged on OK and undone on Cancel.
  int m_hangUndoDepth = -1;

  // `keepRedo` false: the step is dropped, not kept for Redo.
  void undo(bool keepRedo = true);
  void redo();
  // The drags that posed components are taken back and made again in the
  // order they were made in among the design's steps (mitcad#7378,
  // MainWindowJoints.cpp; the model's `undo_pose` and `redo_pose`): whether
  // Undo (`back`) or Redo takes one next. Only in the 3D view with nothing
  // open: a sketch, a command, a drawing and its sketches keep their own.
  bool poseStepNext(bool back) const;
  // Takes it; false when a step of the design is next.
  bool stepPose(bool back);
  void openCommandSearch();
  // Command Search's and Recent Commands' windows, made once: after the
  // design window shows, or at their first use (mitcad#8097).
  void makeCommandSearches();
  // Recent Commands (R, mitcad#3492): the command search's dialog with the
  // commands started last.
  void openRecentCommands();
  // Tools > Keyboard Shortcuts, at the context the window is in and its
  // toolbar tab (mitcad#7315); at a command's row when `id` is given (a
  // group menu row's Change Keyboard Shortcut…, mitcad#1001; Ctrl-click on a
  // button or a menu row, mitcad#7828). One window that stays open beside
  // the work: raised when it is open, as the user left it but for the row
  // asked for (MainWindowShortcuts.cpp).
  void editShortcuts(const QString& id = QString());
  // Tools > Keyboard Shortcuts on a key's conflicts (mitcad#3804: the
  // message band's Open Keyboard Shortcuts after a disabled shortcut was
  // pressed; ShortcutDialog::showConflicts).
  void editShortcutConflicts(const QKeySequence& key, unsigned context);
  // Keyboard Shortcuts saved, by OK or Apply: this window's menus and
  // actions, and every other window's, have the keys saved (mitcad#7316).
  void shortcutsSaved();
  // The window itself: made at its first use, then shown or raised.
  ShortcutDialog& shortcutEditor();
  void showShortcutEditor();
  // Before the design's window closes: changes not saved in Keyboard
  // Shortcuts are saved or discarded, as the user answers; false when the
  // window stays.
  bool settleShortcutEdits();
  void closeShortcutEditor();
  // Ctrl-click on a command's button or menu row (framework/ShortcutClick).
  void watchShortcutClicks();
  // Switch to Design, Simulate, Make, Render and Drawing (mitcad#7828): what
  // the workspace selector does, for a key; none by default. In a layout
  // without the selector the workspace's tab shown last.
  void registerWorkspaceCommands();
  void switchWorkspace(const QString& workspace);
  // Why the workspace is not offered now; empty when it is.
  QString workspaceMissing(const QString& workspace) const;
  void updateWorkspaceActions();
  // Look At (U5): the sketch plane in sketch mode, else the selected plane,
  // planar face, profile or sketch.
  void lookAtSelection();
  // The analysis shown (mitcad#41): its side cut away swapped, or hidden.
  void flipSection();
  void removeSection();
  // The bodies cut where the model's shown analysis says (mitcad#41), or
  // coloured where a shown Print Analysis says (mitcad#620), unless an
  // inspection's panel shows its own.
  void followAnalyses();
  // Whether the analysis shown is a section (Flip and Remove Section
  // Analysis).
  bool sectionShown() const;
  // Print Analysis kept in the document (mitcad#620,
  // MainWindowPrintAnalysis.cpp): the shown one's overhangs and thin walls
  // over the bodies, computed again when it, its bodies or the design
  // change (the model keeps the results by the bodies' content and the
  // settings), soon after the refresh; overhangs and walls as model jobs.
  // A shown Draft Analysis (mitcad#2166) likewise: its classes over the
  // bodies.
  void followPrintAnalysis();
  void computePrintAnalysis(quint64 generation);
  void presentPrintAnalysis(const QString& kind, const QString& name, const Inspection& result,
                            const QString& error);
  // A shown Curvature Comb's curves of the open 2D or 3D sketch
  // (mitcad#5804) drawn by the sketch itself, so that their combs follow a
  // drag; none while an inspection panel shows its own. The shown analysis
  // without them is what the view's overlay draws
  // (printOverlayAnalysis).
  void followSketchCurvatureComb();
  QJsonObject printOverlayAnalysis() const;
  void showPrintOverlay(const QJsonObject& overlay);
  QByteArray m_printKey;       // what the overlay shows: the analysis, the design, its bodies' shapes
  quint64 m_printGeneration = 0; // a newer one drops a computation that waits
  // Sets the plane the bodies are cut at, logging a change; showSection
  // also redraws.
  bool setSection(const QJsonValue& plane);
  // showSection's and showDraggedSection's change of the plane: a round at
  // it, or the bodies shown at once; while a drag goes on and a View round
  // of an older plane runs, nothing until that round lands (mitcad#3662).
  void moveSection(const QJsonValue& plane);
  // Whether the view shows the edited sketch: sketch mode, and also while
  // a command started in it (Offset, Mirror, Project, ...) has its panel
  // open (mitcad#223).
  bool sketchShown() const;
  // Whether a 2D or a 3D sketch is edited, also under a command's panel
  // opened in it: Recent Commands (R, mitcad#3492) is off and records
  // nothing then. sketchShown() alone misses a 3D sketch, whose drawing is
  // not the 2D sketch's.
  bool sketchEditing() const;
  // The plane the bodies are shown cut at: the sketch's while Hide Above
  // Sketch is on and the sketch is shown, else Section Analysis' (null:
  // whole).
  QJsonValue cutPlane() const;
  // The faces where the section cuts the shown bodies, for the view
  // (`preview`: a feature preview's bodies with its clips, mitcad#943).
  void showSectionCaps(const std::vector<BodyDisplay>& bodies, bool preview = false);
  // The one hatch spacing of a section's caps (mitcad#5023) over the
  // design's bodies shown (SectionHatchBoxes: each by its whole shape),
  // kept as m_sectionHatchSpacing: measured as the view shows the bodies
  // (showBodies) and as a View round starts, and taken by every cap of the
  // section, a round's and those worked out as the section is drawn (Hide
  // Above Sketch, a feature preview's, whose own bodies and tools do not
  // change it).
  double sectionHatchSpacingOf(const std::vector<BodyDisplay>& bodies);
  std::shared_ptr<SectionHatchBoxes> m_hatchBoxes;
  double m_sectionHatchSpacing = 0.0;
  // Section Analysis off the UI thread (mitcad#438; MainWindowSection.cpp).
  // The bodies a plane cuts, as modelBodies collects them before their
  // clip: by index into its bodies, each with its target ({body,
  // occurrence}) and its key in the kept clips (sectionClipKey).
  struct SectionTargets {
    QJsonValue plane;
    std::vector<std::size_t> which;
    QJsonArray targets;
    QStringList keys;
  };
  // A body clipped at the plane of the kept clips: the body's shape that
  // was clipped and what is left (null when its clip failed, with its
  // error), and its caps when a round worked them out with the clip
  // (mitcad#3086; null for a clip made on the UI thread).
  struct SectionClip {
    std::shared_ptr<geometry::Shape> source;
    std::shared_ptr<geometry::Shape> shape;
    QString error;
    std::shared_ptr<const SectionCaps> caps = nullptr;
  };
  // What the plane did to the bodies shown at it last (mitcad#1230), as
  // displayBodies found them: the bodies whose clip failed (shown whole),
  // by uid with their errors, and how many it cut, kept whole and removed
  // whole.
  struct SectionOutcome {
    QJsonValue plane;
    QStringList failed;
    QStringList errors;
    int cut = 0;
    int kept = 0;
    int removed = 0;
  };
  // The panel's measurement, waiting to be prepared, then for its round
  // (posted), with the document's revision it was prepared at: a model job
  // does not stop it (mitcad#3086), and one that changed the design
  // meanwhile has it measured again. `asked`: since it was asked for, for
  // the latency line (mitcad#3408).
  struct SectionMeasurement {
    quint64 id = 0;
    QJsonObject query;
    QPointer<QObject> context;
    Measured done;
    bool posted = false;
    qint64 revision = -1;
    QElapsedTimer asked;
  };
  // The clips kept for the plane last clipped (by key), for every way the
  // bodies are shown at that plane again (visibility, the round's own
  // display), the measurement asked for and what the plane did to the
  // bodies last shown. While Section Analysis' plane has bodies the kept
  // clips lack (a new plane, a body changed or shown), the view shows what
  // the kept clips have (an older plane's) and the others whole until a
  // round brings their clips: never clipped on the UI thread (mitcad#3086,
  // `pending`; `scheduled`: catchUpSection is queued or waits for the
  // model's idle point; `fromRounds`: the kept clips are a round's, not
  // Hide Above Sketch's, whose plane's clips are not shown meanwhile).
  // `planeChanged`: since Section Analysis' plane changed last, until the
  // view has shown it (the latency line, mitcad#3408; invalid then).
  // `following`: a drag of the panel's handle moves the plane
  // (showDraggedSection, mitcad#3662); `roundPlane`: the plane of the View
  // round started last; `lastFrame`: since the drag's last frame was shown;
  // `dragEnded`: the handle was let go (endSectionDrag, mitcad#5028) and the
  // panel's answer for the plane dragged to has not come yet (showSection,
  // keepDraggedSection); `held`: the frame of the section's plane that
  // landed in between (mitcad#7137), drawn if the answer leaves the plane
  // as it is and dropped if it moves it.
  struct HeldSectionFrame {
    QJsonValue plane;
    std::function<void()> show;
  };
  struct SectionState {
    QJsonValue plane;
    QHash<QString, SectionClip> clips;
    std::optional<SectionMeasurement> measurement;
    quint64 measurements = 0;
    SectionOutcome outcome;
    bool pending = false;
    bool scheduled = false;
    bool fromRounds = false;
    QElapsedTimer planeChanged;
    bool following = false;
    QJsonValue roundPlane;
    QElapsedTimer lastFrame;
    bool dragEnded = false;
    std::optional<HeldSectionFrame> held;
    // The view's stand-in for a cut that is late (mitcad#8164,
    // showSectionStandIn): `standIn`: it is shown; `standInWhole`: over the
    // bodies whole, not over the kept clips; `standInAsked`: a timer runs to
    // look whether one is needed; `late`: since the view fell behind the
    // section's plane, or showed its last frame while behind.
    bool standIn = false;
    bool standInWhole = false;
    bool standInAsked = false;
    QElapsedTimer late;
  };
  // The warning of the shown section's failed clips (mitcad#1230), once
  // per section and set of failed bodies: posted (the message band, the
  // status line), with each body's error in the message history, when the
  // set changes; withdrawn when the section is hidden or cuts them again.
  // The kept analysis' row in the browser's Analysis folder shows it too,
  // or that its plane cuts no shown body. Called by showBodies.
  void reportSectionClips();
  // The name the warning gives the section shown: the kept analysis', the
  // Section Analysis panel's (the analysis it edits) or, at the sketch's
  // plane, the Sketch Palette's Above Sketch.
  QString shownSectionName() const;
  // The section warning reported (`key`: the section and its failed
  // bodies with their errors; `text`: the warning posted).
  struct SectionReport {
    QString key;
    QString text;
  };
  // modelBodies, or with `unclipped`, the bodies before their clip with
  // what the plane cuts (no face looks).
  std::vector<BodyDisplay> displayBodies(SectionTargets* unclipped) const;
  // The bytes of an appearance's embedded texture image of `map` (the
  // `appearance_image` query; empty when it has none): a design's own, or
  // a built-in wood's or panel's (mitcad#2186).
  QByteArray embeddedImage(const QString& id, const QString& map) const;
  // An appearance's texture images found for the view and the renderer:
  // against the design's folder, embedded ones through embeddedImage
  // (mitcad#5876: a command's preview too).
  void resolveTextures(Appearance& appearance) const override;
  // The cut bodies' shapes from the kept clips. At Section Analysis' plane
  // (mitcad#3086) the missing ones show what the kept clips have of them
  // (an older plane's clip of the same shape) or are whole, and a round
  // brings them (SectionState::pending, catchUpSection); at the sketch's
  // plane (Hide Above Sketch) they are clipped here and kept.
  void useClips(const SectionTargets& cut, std::vector<BodyDisplay>& bodies) const;
  // After the bodies are shown with clips missing (SectionState::pending):
  // the round that brings them, once no View round runs or waits and the
  // model is idle. Never clips on the UI thread.
  void catchUpSection();
  // After a drag's passed round was not drawn while a model job ran
  // (mitcad#5028): the round of the plane the section has now, once the
  // model is idle, unless one runs or waits already.
  void cutDraggedToPlane();
  // Starts the round that clips the bodies at m_section and meshes them
  // for the view, which shows them when it is ready; false when there is
  // nothing to clip (the kept clips have them) or it cannot start.
  bool startSectionRound();
  // A round's clips, on the UI thread once it is done: kept, and shown
  // while the plane is still the section's.
  struct SectionRound;
  void showSectionRound(const std::shared_ptr<const SectionRound>& landed, const QJsonValue& plane,
                        const QString& error);
  // Whether a frame at `plane` is not drawn now that the handle was let go
  // (mitcad#4530, mitcad#7137): one of a plane the drag passed never is (the
  // section's plane is cut instead), one of the section's plane waits for
  // the panel's answer (SectionState::held), which draws it with `show` or
  // drops it.
  bool holdSectionFrame(const QJsonValue& plane, std::function<void()> show);
  // Draws a landed frame at `plane` once the model is idle, unless
  // holdSectionFrame keeps it back then.
  void drawSectionFrame(const QJsonValue& plane, const std::function<void()>& draw);
  // A cut that takes longer than an answer may (mitcad#8164): until its round
  // lands, the view clips the bodies it has drawn at the section's plane, a
  // stand-in without caps that follows each newer plane by moving one clip
  // plane. sectionLate: a round of a plane the view does not show runs or
  // waits, or is held. followSectionStandIn: after the plane changed, moves
  // the stand-in, or shows one once the cut is late (awaitSectionStandIn).
  // moveSectionStandIn: over the kept clips where they hold all that the
  // plane keeps, else over the bodies whole. showSectionStandIn: gives the
  // view the plane, or ends the stand-in when the cut is not late any more;
  // also at the end of showBodies, as the view drops it with new bodies.
  bool sectionLate() const;
  void followSectionStandIn();
  void awaitSectionStandIn();
  void moveSectionStandIn();
  void showSectionStandIn();
  // The panel's answer after a drag came: the frame held for it is drawn
  // when the section stays at its plane, else dropped.
  void settleHeldSectionFrame(const QJsonValue& answered);
  // The round's bodies kept at `plane` as clips that failed with `error`:
  // shown whole with the warning (mitcad#1230), not clipped on the UI
  // thread instead (mitcad#3086).
  void keepFailedClips(const SectionRound& round, const QJsonValue& plane, const QString& error);
  // Prepares and posts the waiting measurement: behind the View round that
  // runs or waits (mitcad#3408: the worker measures as soon as the clips
  // are made, while the view draws them), else once the view has every
  // clip of the plane.
  void measureIfWaiting();
  // In sketch mode, for UI tests: how far each shown body reaches in front
  // of the sketch plane (at most 0 with Hide Above Sketch).
  void logSketchReach(const std::vector<BodyDisplay>& bodies);
  // Cosmetic threads on the shown bodies (the threads query),
  // MainWindowThreads.cpp: the design's own are read here, those of linked
  // designs and library components off the UI thread, once per body and
  // geometry (mitcad#6716), and drawn when they have come.
  void showThreads(const std::vector<BodyDisplay>& bodies);
  // The rings read so far drawn, with the log's count of the threads.
  void drawThreads();
  // The threads of the linked bodies shown that are not known, asked for
  // once the model is free.
  void readLinkedThreads();
  // The punched forms of sheets shown flat (mitcad#3265,
  // MainWindowSheet.cpp): each drawn on the Flat Pattern's viewed surface as
  // its Punch says (formed, footprint or center mark), from the
  // `flat_pattern` query's `forms`.
  void showFlatForms(const std::vector<BodyDisplay>& bodies);

  // New Design: the window that shows the new design (this one or a new
  // one), or null when it was cancelled or deferred.
  // `made` is called with that window once the new design is in it, also
  // when it was deferred.
  MainWindow* newDocument(const QString& preset = QStringLiteral("hybrid"),
                          const std::function<void(MainWindow*)>& made = {});
  // An untitled design with no file, no name of its own (not a version or
  // an import opened as a new design, mitcad#2455), no changes, no
  // features and no bodies, and no job computing (mitcad#2168). Whether an
  // open may take its window is WindowManager::reusable's to say.
  bool emptyUntitledDesign() const;
  // What emptyUntitledDesign asks that a job does not change: no design
  // (the Start page after the last one closed), or an untitled one with no
  // file, no name of its own and no changes. Read while a job computes too
  // (mitcad#3821): such a window is reused for an open once its job is
  // done (WindowManager::openFile), instead of a new tab beside it.
  bool untitledAndUnchanged() const;
  bool deferForNativeCommand(std::function<void()> action);
  void clearNativeCommandContinuation();
  QMetaObject::Connection m_nativeCommandContinuation;
  // File › Open… (mitcad#2628, files/MainWindowOpenSave.cpp): the places
  // dialog (files/PlaceDialogs.hpp) shown at `place` ("" This computer),
  // then what was chosen there opened.
  void openDocument(const QString& place = QString());
  // Open's system file dialog (This computer's Browse…, Open from Project's
  // Another File…): a design, or a file Open imports; `readOnly` opens a
  // design without its edit lock; `asked`: unsaved changes asked already.
  void openFromComputer(bool readOnly = false, bool asked = false);
  // A file chosen in Open…'s places opened: as the system dialog's choice
  // (`replacing`: in this window), read-only for a design when asked.
  void openChosenFile(const QString& path, bool replacing, bool readOnly);
  bool save();
  // Save As without its places: the project picker in a project, else the
  // file dialog (a new design's save, a read-only window's copy).
  bool saveAs();
  // File › Save As… (mitcad#2628): the places dialog (This computer, a
  // project, MitCad Cloud), then the save there.
  bool saveAsPlace();
  // Save As › MitCad Cloud (mitcad#2628): the design as a new MitCad Cloud
  // project of its own, as publishing an untitled design makes one; the
  // window's design is the project's from then on.
  bool saveAsToCloud();
  // Save As's file dialog, without the project picker: Save on This
  // Computer… of a new design's save (mitcad#2183).
  bool saveAsFile();
  // A version recorded (recordVersion), or why not.
  struct VersionRecord {
    // What the status bar says after the save ("Saved bracket.mitcad as
    // version 3 (abc1234).", "Saved ..., but the version was not recorded:
    // ..."), red when `problem`.
    QString status;
    bool problem = false;
    // Recorded, or the file's content in the latest version already
    // (including commits with cleanup warnings).
    bool preserved = false;
    // When not preserved: why, as a sentence of its own ("The version of
    // bracket.mitcad was not recorded: HEAD is detached ..."); empty when
    // the user cancelled.
    QString failure;
  };
  // Writes the design file to `path`; in a project with version history
  // (P12d) also records a version with `description` (empty: the
  // automatic message of the undo steps since the last save). With
  // `required` the version is required (Save and Restore, mitcad#114):
  // false when none was recorded, even though the file may have been
  // written, and `required` says why (`failure`, empty when cancelled), so
  // that the caller writes nothing over those bytes.
  bool writeFile(const QString& path, const QString& description = QString(), VersionRecord* required = nullptr);
  // A save's failure as the user was told it, kept in the recent actions
  // so that a report sent after it carries it (mitcad#4218).
  void noteSaveFailure(const QString& failure);
  // A save to `path` that wrote nothing (mitcad#7821): a Critical dialog names
  // the file and `reason`, and says that unsaved changes stay unsaved. The
  // design's modified mark and its autosave are left as they are. An agent's
  // save gets it as the status, not as a dialog. `english` is the reason for
  // the report; `required` as in writeFile.
  void showSaveFailure(const QString& path, const QString& reason, const QString& english,
                       VersionRecord* required = nullptr);
  // The folder of `path` is not there, for example renamed in a file manager
  // while the design was open: told as a failed save, and true. Save makes no
  // folder.
  bool refuseMissingFolder(const QString& path, VersionRecord* required = nullptr);
  // What follows writing the document's design file (`content`) to path:
  // the document is that file's now (mark_saved) and its autosave goes.
  // `preview`: the 3D view as the save wrote it into the file, for the
  // Start tab's preview too (null: none), and `previewPng` its file's
  // bytes. `status`: what the status bar says (empty: "Saved <path>"), red
  // when `problem`. Returns how long storing the results took (ms), for the
  // save's own line of its times (writeFile).
  qint64 afterSaved(const QString& path, QByteArrayView content, const QImage& preview, const QByteArray& previewPng,
                    const QString& status = QString(), bool problem = false);

  // Versions (P12d, files/MainWindowVersions.cpp): Save in a project with
  // version history (a folder with .mitcad/project.json at the root of a
  // git repository) records a version; autosave never does.
  void registerVersionCommands();
  // File > Save with Description: a version with a description.
  bool saveVersion();
  // The project with version history a file is in; none with the reason.
  std::optional<rust::Box<Project>> versionedProject(const QString& path, QString* why = nullptr) const;
  // Who records versions ("Name <email>"): the project's or git's
  // configured author, else Preferences' default author; asked when none
  // has one (an older project, files/VersionDialogs.hpp). None when
  // cancelled.
  std::optional<QString> versionAuthor(const Project& project);

  // Local and Cloud projects (mitcad#89, files/MainWindowProjects.cpp):
  // the window's current project, which the indicator, remote work and
  // Project Settings follow, never the design's path.
  void registerProjectCommands();
  // The current project's folder when it keeps versions, else "".
  QString projectRootWithHistory() const;
  // The current project changed (`check`: its remote is checked).
  void setCurrentProject(const ProjectState& project, bool check);
  // A design opened or saved: the current project is its project (none
  // for a loose file).
  void followFileProject(const QString& path);
  void updateProjectIndicator();
  // File > New Project: the dialog, then the empty project in the Projects
  // panel (mitcad#145).
  void newProject();
  // What New Project chose: a project made (shown in the Projects panel, a
  // design it took from its folder opened, or the design `moving` saved
  // into it), Open It or Open It Instead. True when a project is the
  // current one now.
  bool handleNewProject(const std::optional<NewProjectResult>& result, const QString& moving);
  // A project made current with a design: a folder (asked when empty)
  // recognised; a project opens with a design, anything else goes to New
  // Project. `ask`: unsaved changes are asked about first. `inspected`:
  // the folder's inspect_folder answer when the caller has it (not
  // inspected again). For the callers that need the project current (Open
  // Recent's projects, the Projects panel's actions such as Sync Now of
  // another project, New Project's Open It, a clone); Open Project… and
  // the Projects panel's Open Project browse (browseProjectFolder).
  void openProjectFolder(const QString& folder = QString(), bool ask = true,
                         const QJsonObject& inspected = QJsonObject());
  // Open Project…'s project picker (Another Folder… the folder dialog, or
  // Browse Community… the Start page's community): the folder chosen, ""
  // when cancelled or nothing is left to open.
  QString askProjectToOpen();
  // Open Project… (the command, the Start page's tile, File › Open…'s
  // Projects, mitcad#5750; the Projects panel's Open Project of a project
  // without versions, mitcad#5824): a folder (asked in the project picker when
  // empty) recognised; a project with versions shows on the Start page
  // with its designs (the folder chosen inside it opened there), and no
  // design is loaded, no edit lock taken and the window's design and
  // current project stay as they are. A design opens only when one is
  // chosen there. Anything else as openProjectFolder: a project without
  // versions inside another repository opens with a design, any other
  // folder goes to New Project.
  void browseProjectFolder(const QString& folder = QString());
  // An older project without versions: its repository and a first version.
  bool startProjectHistory(const QString& root);
  // A project shows in the Projects panel and its design opens: `design`
  // (relative), else the one opened last, else the newest; none (an
  // untitled design in the project) when it has none (mitcad#145).
  // `inspected`: the project folder's inspect_folder answer when the
  // caller has it.
  bool openProjectDesign(const QString& root, const QString& design, const QJsonObject& inspected = QJsonObject());
  // Making or opening a project never closes the design open here
  // (mitcad#2461): it replaces it only when the window has no design open
  // (its empty untitled one) or Open in the current window is on. Callers
  // ask about unsaved changes first only when it does.
  bool projectReplacesDesign() const;
  // The window a project opens in: this one when it replaces the design,
  // else a new tab beside it.
  MainWindow* windowForProject();
  // File > Open from Cloud.
  void openFromCloud(const OpenFromCloudOptions& options = OpenFromCloudOptions(), bool ask = true);
  // File > Open Read-Only: a design without an edit lock.
  void openReadOnly();
  // A design opened without its edit lock (the window read-only).
  void openReadOnlyFile(const QString& path);
  // File > Open from Project (mitcad#530): a design chosen in the project
  // browser (projects/ProjectBrowser), opened, or read-only; Another File...
  // the system's dialog of Open or Open Read-Only.
  void openFromProject();
  // File > Project Settings.
  void showProjectSettings();
  // File > Save to Project (mitcad#503): the design saved, as Save As does,
  // in a project chosen in the project picker (mitcad#174) or a new one
  // (the picker's New Project...); the window shows that file and the one
  // the design came from stays where it was.
  // True when the design was saved.
  bool saveToProject();
  // Save of a design that has no file yet (mitcad#2183,
  // app/files/NewDesignSave.hpp): the preference Save of a new design; Ask
  // asks On this computer or To a project when a remote project is known
  // (remoteProjectKnown), else Save As as before.
  bool saveNewDesign();
  // A Cloud project is current, known or in the projects folder.
  bool remoteProjectKnown() const;
  // The design saved into the project at `root`: as `target` (the picker's
  // place), else under its name in the project's top, its name asked in the
  // picker when another design has it there (an untitled design's always).
  bool saveIntoProject(const QString& root, const QString& target = QString());
  // The project picker in the window (mitcad#174, mitcad#176): the project
  // with versions and its folder (relative) selected in the Projects
  // panel, none ("", "") else.
  std::pair<QString, QString> panelProjectSelection() const;
  // Where Save As offers a place in the picker: the design's project and
  // folder, an untitled design's project folder, else the panel's
  // selection or the current project; none ("") for a design in no project
  // with versions (the file dialog).
  std::pair<QString, QString> saveAsProjectPlace() const;
  // The project with versions and its folder (relative) the Start page
  // shows now (mitcad#5750), while the page is shown; ("", "") else.
  std::pair<QString, QString> startPageProjectPlace() const;
  // New work begun from the Start page (mitcad#5750): the window's untitled
  // design (no file, no project folder or name of its own, nothing made in
  // it yet), shown from the page while it shows a project, takes the
  // page's project and folder as the place its first save offers, once.
  // New Design from the page sets it on the new design directly.
  void noteNewWorkPlace(const QString& why);
  // That place, while it can still be used: its project still has versions
  // and the folder is there and writable (the project's top when only the
  // folder went); ("", "") else, and the save then asks as for any
  // untitled design.
  std::pair<QString, QString> usableNewWorkPlace() const;
  // A design saved or moved into a project shows selected in the Projects
  // panel.
  void showDesignInPanel(const QString& path);
  // Open Recent's label of a design: "bracket.mitcad - Robot arm".
  QString recentLabel(const QString& path) const;
  // The Projects panel (mitcad#145, projects/MainWindowProjectsPanel.cpp):
  // projects, folders and designs in one panel, and File > New Design.
  // view.projects and file.new_design.
  void registerProjectsPanelCommands();
  // The panel (none in the AppKit frontend), in a dock above the browser's
  // (Docked) or in a card above the browser's (Floating).
  void createProjectsPanel();
  // `below`: the dock under the Projects dock in the left column (the
  // browser's; the Configuration dock goes between them, mitcad#1020).
  void dockProjectsPanel(QDockWidget* below);
  void addProjectsCard();
  // The Configuration panel (mitcad#1020, browser/MainWindowConfigurationPanel.cpp):
  // the Configuration bar in a left panel of its own between Projects and
  // the browser, shown while the design has options or rows: a card
  // (Floating; its collapsed state remembered) or a dock above the
  // browser's, below the Projects dock (Docked; made after it), returned
  // for createPanels to hide until the design has options.
  void addConfigurationCard();
  QDockWidget* dockConfigurationPanel(QDockWidget* browserDock);
  bool projectsPanelShown() const;
  // Whether the panel shows at the start (mitcad#151): as the user last
  // chose, else hidden (mitcad#1020: File > Open from Project does its
  // job; before, it showed when any project was configured).
  bool projectsPanelShownAtStart() const;
  // `remember`: the user's choice, kept for the next start.
  void setProjectsPanelShown(bool shown, bool remember);
  // The Docked panel's width as the user last dragged it (mitcad#529).
  void restoreProjectsDockWidth();
  // New Project, Open Project, Open from Cloud: the panel shows the project.
  void showProjectInPanel(const QString& root);
  // Its projects read again (after Save, a sync, the focus back).
  void refreshProjectsPanel();
  // The open projects (mitcad#2469, projects/OpenProjects.hpp) told what
  // the windows have now: each window's current project while it has a
  // design open (`self` alone when no window manager lists the windows).
  // After a window's project or design changed and whenever the windows
  // change; every window's panel follows.
  static void updateOpenProjects(MainWindow* self);
  // File > New Design (Ctrl+N): a design named in place in the panel's
  // selected folder of the current project, made as a version and opened;
  // without a current project an untitled design (newDocument, mitcad#175).
  void newDesign(const QString& preset = QStringLiteral("hybrid"));
  // File › New Design…: the preset question every time, then newDesign.
  void chooseNewDesignPreset();
  // Quick New (file.new_design: the quick-access group, the Start page,
  // the project indicator, Ctrl+N; mitcad#3547): the remembered preset, else
  // the question, then newDesign; nothing when the question is canceled.
  void quickNewDesign();
  // The preset of a new design (mitcad#3547, files/NewDesignPreset.hpp):
  // without `always`, the remembered one when there is one; else the
  // question's answer, remembered when Remember my choice is checked. None
  // when the question is canceled (the preference is then as it was). In a
  // project with a design policy (`root`, else the current project's;
  // mitcad#4973) the project's policy comes first: soft, the question with
  // its default preset as the default button; enforced, its one allowed
  // preset without the question, or the question with the allowed ones.
  std::optional<QString> newDesignPresetChoice(bool always, const QString& root = QString());
  // After a change of the settings of the project at `root` (mitcad#4973):
  // every window's design saved in it takes the project's design policy
  // as it is now.
  void followProjectPolicy(const QString& root);
  // What the panel asks for (paths relative to the project at `root`).
  void createDesignInProject(const QString& root, const QString& path, const QString& preset);
  // True when the folder was made. With `nameRefused` given (the Start
  // page's New Folder…, mitcad#5961), a refusal of the name (there already,
  // not a valid name) is put there in words and not told.
  bool createFolderInProject(const QString& root, const QString& path, QString* nameRefused = nullptr);
  // A move or delete: true when it was done. With `nameRefused` given
  // (the Start page's Rename…, mitcad#5673), a rename's refusal of the name
  // (there already, not a valid name) is put there in words and not told.
  bool moveInProject(const QString& root, const QString& from, const QString& to, bool folder,
                     QString* nameRefused = nullptr);
  // `listed`: the project as the caller read it (the Start page), for the
  // question's designs when the panel does not list the project.
  bool deleteInProject(const QString& root, const QString& path, bool folder, const ProjectRow* listed = nullptr);
  // Duplicate Design… (mitcad#6254): a copy of the design's saved file at a
  // place and name asked in the project picker, not opened; a version of
  // its own where the project keeps versions, sent as the other writes are.
  void duplicateDesign(const QString& root, const QString& path);
  // Move to Project… (mitcad#6695): the design at `path` copied into
  // another project as Duplicate Design does, then deleted here as Delete
  // does, one version in each. Its place is `toRoot` and `toFolder` (a
  // drag), or asked in the project picker (`toRoot` ""). One question
  // before anything is written, which names the designs that link it, and
  // the one about the designs it links; open windows of it close first.
  // `moved` gets its new file once it is only there.
  void moveDesignToProject(const QString& root, const QString& path, const QString& toRoot, const QString& toFolder,
                           const std::function<void(const QString& file)>& moved = {});
  // The copy both write (nothing is asked but the author): the design's
  // saved file at `source` to `target`, its version recorded, then
  // `written` with what the user is told, then finishDesignCopy. False
  // when nothing was written, which is told here.
  bool copyDesignFile(const QString& source, const QString& target, bool bring, bool moving,
                      const std::function<void(VersionRecord& status)>& written);
  void openPanelDesign(const QString& path);
  // Several designs selected in the panel (mitcad#8212), the current row's
  // last: each in a window or tab of its own, one open already brought
  // forward, the last one in front. With Open in the current window the last
  // one takes this window, after the question about its changes (cancelled:
  // nothing opens), and the others open beside it.
  void openPanelDesigns(const QStringList& paths);
  // Other files of a project (mitcad#2204): one opened with the system's
  // app (a failure told in words); files copied into `folder` of the
  // project at `root` (none given: asked with the file dialog), one
  // version (false: none was made); the changes of the files at `path` (""
  // all) recorded, one version. A file over 100 MiB is recorded only after
  // a question.
  void openProjectFile(const QString& path);
  bool addFilesToProject(const QString& root, const QString& folder, QStringList files);
  void recordProjectFiles(const QString& root, const QString& path);
  // add_files or record with the large files' question: a `too_large`
  // refusal asks, and Record Anyway sends the command again with
  // `allow_large`.
  std::optional<QJsonObject> projectWriteLarge(const QString& root, QJsonObject command, const QString& title);
  void panelVersionHistory(const QString& root, const QString& path);
  // Sync Now of a project: another project is opened first (as Open
  // Project).
  void panelProjectAction(const QString& root, const QString& id);
  // Project Settings of a project in the panel (mitcad#152, #153): the
  // current project's as File > Project Settings, another's without
  // opening it (its remote work is not this window's).
  void panelProjectSettings(const QString& root);
  // A version recorded in another Cloud project than the current one: sent
  // in the background when versions are sent at once.
  void sendPanelProjectVersions(const QString& root);
  void addExistingProjectFolder();
  // Remove Project (mitcad#1562): after a confirmation of what goes (the
  // core's remove_project dry run), the folder stops being a project and
  // keeps its designs; the project's open designs close in every window
  // (saving asked first), and it leaves the Projects panel.
  void removeProject(const QString& root);
  // A command that changes a project's tree (create_folder, new_design,
  // move, delete) as a version, by the project's author, pushed as Save's
  // versions are; none when it was refused or cancelled. A refusal is told,
  // or with `refused` given only put there (the caller asks).
  std::optional<QJsonObject> projectWrite(const QString& root, QJsonObject command, const QString& title,
                                          QJsonObject* refused = nullptr);
  // The project picker's New Folder (mitcad#1649) for a Place picker: the
  // folder made with the Projects panel's create_folder (projectWrite: a
  // version of its own, pushed as the panel's), its refusal handed to the
  // picker; the panel read again.
  void offerNewFolder(ProjectPickerOptions& options);
  // The open design was moved or renamed to `path`: the window's file, its
  // version base and its edit lock follow.
  void openDesignMoved(const QString& path);
  // Where Save puts an untitled design: the panel's selected folder of the
  // current project, or "".
  QString projectsPanelFolder() const;
  // Names typed in the Projects panel (mitcad#1268): `on` shows where the
  // name is typed (the card expanded, the panel or its dock shown, not
  // remembered for the next start), off puts the panel back as it was. A
  // refusal of the panel's name (it is there already, not a valid name)
  // opens its editor again with the message at the row; other refusals,
  // and names given elsewhere, are told in a sheet.
  void showProjectsForNaming(bool on);
  void projectNameRefused(const QString& root, const QString& path, const QString& from, const QString& title,
                          const QJsonObject& refused);
  // Before Save writes over its file in a project with history: true to
  // write (unchanged outside Mitcad, or Save as New Version chosen, which
  // records a change made outside first), false for Save As, none to
  // cancel: by the user (`failure` left empty) or because the status could
  // not be read or the change made outside not recorded (`failure` says
  // so; mitcad#114).
  std::optional<bool> askVersionConflict(const Project& project, const QString& path, const QString& author,
                                         QString& failure);
  // Records the saved file as a version. The displayed warning and the
  // preservation are separate: a failed or skipped commit (`preserved`
  // false) must stop an overwrite that requires the version (mitcad#114).
  VersionRecord recordVersion(const Project& project, const QString& path, QStringList paths,
                              const QString& message, const QString& author);
  // A file renamed outside Mitcad (m_renamedFrom): its rename recorded as a
  // version of its own while its content is as renamed; else the old path
  // goes with the next version (returned).
  QStringList recordRename(const Project& project, const QString& path, const QString& author);
  // The file's blob ids as opened or saved (m_versionBase).
  void rememberVersionBase(const Project& project, const QString& path);
  // Before a file is opened: one renamed outside Mitcad takes its display
  // state along from the path it had; returns that path (absolute) or "".
  QString followRename(const Project& project, const QString& path);
  // The status bar's project, branch and version of the open file.
  void updateVersionStatus();
  // File > Version History (P12e, files/VersionHistory.hpp): the open
  // file's versions, compared; Open, Restore or Save Copy As of one.
  void showVersionHistory();
  // The same of a design file open here or not (mitcad#8207: a card of the
  // Start page, the Projects panel): one open in another window shows there;
  // one that is not open is not read, so its versions are compared with each
  // other only. A file that is gone or has no versions is said.
  void showVersionHistory(const QString& design);
  // Its window, and what was chosen in it.
  void showVersionsOf(const QString& design);
  // Open: a version as a new, untitled design ("part v3") that Save As
  // keeps, read and computed as a job (asks about unsaved changes first);
  // false when canceled (`error` empty) or failed. openChosenVersion does it
  // in this window for the `open` design, else where the Start page's Open
  // puts a design, and says a failure.
  void openChosenVersion(const QString& file, const FileVersion& version, bool open);
  bool openVersion(const QString& file, const FileVersion& version, QString& error);
  // Restore of a design that is not open: asked, then the design opened for
  // its edit lock, and restored in its window.
  void restoreClosedVersion(const QString& file, const FileVersion& version, int next);
  // A version made of a design of any project, open or not: a sync of that
  // project waited for before it, and the version sent after it.
  void waitForBranchOf(const QString& file);
  void sendVersionOf(const QString& file);
  // Restore: asked (the open design's unsaved changes saved as a version
  // first, or dropped), the version recorded as the latest (number `next`)
  // and the file opened again. `asked`: the question was answered already.
  void restoreVersion(const QString& file, const FileVersion& version, int next, bool asked = false);
  // Save Copy As: a version written as a file of its own, which in a
  // project with history is recorded as a version of that file.
  void saveVersionCopy(QWidget* parent, const QString& file, const FileVersion& version);
  // Duplicate Design and Save Copy As (files/MainWindowDesignCopy.cpp).
  // The question about linked designs outside the project of the copy's
  // place `target` (mitcad#6383), asked once and before anything is
  // written: true, copied into its parts folder and linked there (the
  // default); false, their components keep the bodies saved; none when
  // cancelled. `linked` as designs_to_bring lists them; empty: not asked.
  std::optional<bool> askBringLinked(QWidget* parent, const QString& title, const QStringList& linked,
                                     const QString& target);
  // After the copy at `target` is written, with its version in `status`
  // (`recorded`: in a project with versions): sent with the designs brought
  // along, the Projects panel read again and the outcome told, a warning
  // when the copy does not follow all it links.
  void finishDesignCopy(const QString& target, const CopiedDesignFiles& copied, VersionRecord status, bool recorded);
  // Whether a project with versions is this window's.
  bool isCurrentProject(const ProjectState& place) const;
  // The bridge's paths, with '/'.
  static QStringList pathList(const rust::Vec<rust::String>& paths);
  // The window's comparisons: a version with the open design (nothing
  // computed), and with the geometry (the versions computed as a job;
  // nothing when cancelled).
  VersionComparisonAnswer compareWithOpenDesign(const QString& file, const FileVersion& version);
  std::optional<VersionComparisonAnswer> compareVersionGeometry(const QString& file, const FileVersion* before,
                                                                const FileVersion& version);
  // A version's preview, when it has none: the view as it is, kept by the
  // design file's blob id (versionThumbnailPath). `shown`: the view as a
  // save drew it already (designPreviewImage), else it is drawn here.
  void saveVersionThumbnail(const QString& blob, const QImage& shown = {});
  // Releases (mitcad#3548): Version History's Mark as Release of a version
  // (the author asked as Save asks; recorded as a version of its own and
  // sent as Save's are), and the release the open design's saved state is,
  // given to the document for its drawings' {release} field (none while it
  // has unsaved changes or is no release's content).
  VersionReleaseResult markVersionRelease(const QString& file, const FileVersion& version, const QString& name);
  void applyVersionRelease(const Project& project, const QString& path);
  // Milestones (mitcad#8118). changeMilestone runs mark_milestone,
  // rename_milestone or remove_milestone (`change`) on the design `file` as
  // Mark as Release runs its own: it answers `status`, or `failure` of the
  // reason. markSavedMilestone marks the version just saved and says so, or
  // why not. milestoneNames: those of the design's milestones.
  VersionMilestoneResult changeMilestone(const QString& file, QJsonObject change, const QString& status,
                                         const std::function<QString(const QString& why)>& failure);
  bool markSavedMilestone(const QString& file, const QString& name, const QString& note);
  QStringList milestoneNames(const QString& file) const;
  // The milestones whose content the links took, by component; and every
  // window's linked rows shown again after a milestone changed.
  QHash<QString, QString> milestonesOfLinks(const QVector<TakenLink>& links) const;
  void showMilestonesOfLinks();
  // Remote repositories (P12 remote, files/RemoteController.hpp): what the
  // controller asks the window about the open design.
  void createRemote();
  // Edit locks (mitcad#89, files/MainWindowLocks.cpp, files/LockController):
  // the controller of the open design's lock, and the window's read-only
  // mode, which refuses every edit where it passes: the commands'
  // availability (isAvailable), the model commands (command(): only those
  // that change no design, such as isolation and the section analyses, and
  // exporting), writing the design's file (writeFile), sketch mode and
  // command panels.
  void createLocks();
  // How long the design has been open and worked on (mitcad#6378,
  // files/MainWindowWorkTime.cpp): what the user does in the window, for
  // the edit lock and the count; the times start with a design installed
  // (not with the open one read again) or shown as the Start page is left,
  // and end when no design is open.
  void createActivity();
  void beginWorkTime();
  void endWorkTime();
  // Something was done in the design now, or its window or tab was chosen.
  void noteWork();
  // Another design's window or tab becomes the active one.
  void pauseWorkTime();
  // The session's times given to `document`, for its next stamped save.
  void countWorkTime(const Document& document) const;
  bool windowReadOnly() const;
  // Whether a command is available in a read-only window: viewing,
  // inspecting, exporting, files, projects and versions.
  static bool readOnlyCommand(const CommandDef& def);
  // The same as things are now: also Undo and Redo while a drag's pose is
  // what they take next (mitcad#7378), as a pose changes no design.
  bool changesNothing(const CommandDef& def) const;
  // Whether a model command changes nothing of the design (allowed in a
  // read-only window).
  static bool readOnlyModelCommand(const QString& name);
  // In a read-only window: refuses `what` with the reason (status bar,
  // log) and returns true; else false.
  bool refuseReadOnly(const QString& what);
  void readOnlyChanged();
  // Movement levels of components (mitcad#5279, MainWindowMovement.cpp,
  // motion/MovementLevels.hpp; app/COMMANDS.md "Mode: Play, Joints and
  // Full"): the Mode button's commands (Mode, Play, Joints, Full, Cycle
  // Mode), the window's level and its ceiling (read-only, the root's
  // policy), given to the model (`set_movement_level`) and shown by the
  // project indicator beside the lock's state.
  void registerMovementCommands();
  // After the actions exist: the levels' checks and the first level.
  void setUpMovementLevel();
  MovementLevel movementLevel() const { return m_movement.level(); }
  // Whether the window keeps no change: read-only, or the Mode at Play.
  // The command gates (isAvailable, trigger, command(), refuseReadOnly)
  // refuse what changes the design then, with keepsNoChangeReason().
  bool keepsNoChange() const;
  QString keepsNoChangeReason() const;
  // The user's choice of a level (the Mode menu, a level's command, Cycle
  // Mode, an agent's ui_command); `from` for the log.
  void chooseMovementLevel(MovementLevel level, const QString& from);
  // The ceiling again from the read-only state and the root's policy: the
  // level drops or comes back (readOnlyChanged, refreshScene).
  void followMovementCeiling();
  // The level changed from `before`: the model told, the checks, the
  // indicator, the log; leaving Play puts components shown moved back.
  void movementLevelChanged(MovementLevel before, const QString& why);
  // The Mode button's menu of the three levels at the pointer.
  void showMovementMenu();
  // Joints refuses posing (pose_occurrence, pose_occurrences, pose_by_move,
  // redo_pose, Pose Component…):
  // the reason, or empty when allowed.
  QString posingRefusal() const;
  // Play's view-only joint motion (mitcad#5279): components shown moved
  // along their joints by a drag's preview, kept on release and never
  // written; gone with Reset Pose, leaving Play or the next refresh.
  void keepPlayMotion(const QString& name);
  void clearPlayMotion(const QString& why);
  bool playMotionShown() const override { return m_playMoved; }
  void resetPlayMotion() override;
  bool m_playMoved = false;
  MovementLevels m_movement;
  // The level last given to the model, so that a new document is told too.
  QString m_movementSent;
  // Asking before keeping a change that moves components off assembly
  // constraints that hold now (mitcad#5818, MainWindowConstraintQuestion.cpp).
  // tellConstraintQuestions: the model told that the window asks.
  // answerConstraintQuestion: after the model refused `cmd`, the question
  // when the refusal was for such rows (NotAsked otherwise); Continued puts
  // the same command's answer, kept inside `break_constraints`, in
  // `answer`; Failed puts why that failed in `error`.
  enum class ConstraintAnswer { NotAsked, Continued, Declined, Failed };
  void tellConstraintQuestions();
  ConstraintAnswer answerConstraintQuestion(const QJsonObject& cmd, QJsonObject& answer, QString& error);
  // A read-only window shows a version of its design (the editor's, as
  // fetched), the file and the view left as they are.
  bool showLockedVersion(const QString& commit, QString& error);
  // A read-only window's unsaved changes: saved as a new version of the
  // file all the same (Sync's conflict dialog resolves them), or as a copy.
  bool saveAsNewVersion();
  // Save, Save As and closing in a read-only window: the unsaved changes
  // kept from editing are asked about (Save as Copy, Save as New Version,
  // Don't Save); nothing else is written. None: not read-only.
  std::optional<bool> readOnlySave(bool closing);
  // Live updates (mitcad#89, files/MainWindowLive.cpp): the live controller
  // with the remote's and the indicator's ends; updateLive tells it the
  // current project and the open design.
  void createLive();
  // MitCad Cloud projects (mitcad#1957, cloud/MainWindowCloud.cpp): the
  // controller and the File › MitCad Cloud commands.
  void createCloud();
  void registerCloudCommands();
  // While MitCad Cloud is not available (mitcad#2988, CloudConsent.hpp):
  // its commands (cloud.*, Help › My Reports…, Library Manager…, Submit to
  // Community Library…) not there at all (setCommandUnavailable), before
  // the menus and the ribbon are made.
  void hideUnavailableCloudCommands();
  // Publish Design to MitCad Cloud… (mitcad#2470): a copy of `design` (""
  // the window's open design; its unsaved changes asked about first) as a
  // MitCad Cloud project of its own, its details asked by the Start page's
  // add card (mitcad#2480, showStartPublishCard); the design stays where it
  // is, open. An untitled design (owner 26.11.2026) is not asked about: it
  // is saved in the new project instead, which its later saves go to.
  void publishDesignToCloud(const QString& design);
  // The window's untitled design written to a folder of its own for the
  // publish card (a copy; the window keeps it untitled); "" when it could
  // not be (said in the status bar). Leftover folders of earlier ones, a
  // day old, go.
  QString stageUntitledDesign();
  // The untitled design published: saved as the only design of its new
  // project's working copy at `root`, the window's design from then on;
  // that file, "" when the window has another design now or the save failed.
  // `from`: the saved design Save As › MitCad Cloud took (mitcad#2628), ""
  // the untitled one.
  QString savePublishedCopy(const QString& root, const QString& from = QString());
  // The project storage's MitCad Cloud choice (mitcad#2628), shared with the
  // commands that stay registered: whether MitCad Cloud is on (the choice
  // offered); New Project in MitCad Cloud (cloud.new_project, New Project's
  // Storage MitCad Cloud): the Start page's card of My public projects, else
  // its dialog; the move of the project in `root` to MitCad Cloud
  // (cloud.move_project, Project Settings' storage change, the Start page's
  // project menu): its unsaved changes asked first when it is the window's,
  // signed in first, then the Start page's card in its move form.
  bool mitcadCloudOn() const;
  void newMitCadCloudProject();
  void moveProjectToMitCadCloud(const QString& root);
  // MitCad Cloud on or off (mitcad#2322): its commands shown while on,
  // Turn on MitCad Cloud… while off; the account indicator follows
  // (mitcad#2628).
  void updateCloudCommands();
  // File › Project and the commands of the File menu of mitcad#2628
  // (files/MainWindowProjectMenu.cpp): Close Project, Sync's way and Open
  // in Browser's page per project kind (projectmenu::syncWay), registered
  // after the remote's; the submenu named after the current project and
  // its kind, with New Project… and Open… only while there is none
  // (updateProjectMenu, as the project changes and the menus are built).
  void registerProjectMenuCommands();
  void updateProjectMenu();
  void syncProject();
  void openProjectInBrowser();
  void closeProject();
  // File › Project › Export Drawing Pack… (mitcad#3493,
  // files/MainWindowDrawingPack.cpp): designs of the project read without
  // a window, their STEP, 3MF, drawing PDF and DXF files written into one
  // folder, named with the pack's prefix and date and time.
  CommandDef drawingPackCommand();
  void exportDrawingPack();
  // Solid › Create › Wing Parts… (mitcad#7785,
  // files/MainWindowWingParts.cpp): what a Wing Structure is cut from, its
  // files written into a folder and its flat parts nested.
  CommandDef wingPartsCommand();
  void showWingParts();
  // Export… (mitcad#2628): the other kinds of file it hands over to their
  // commands (a snapshot of the view, the timeline as a script, the open
  // drawing's formats), each as its command's id and the type's text, those
  // enabled now.
  QVector<QPair<QString, QString>> otherExports() const;
  void updateLive();

  // Autosave (P8, files/MainWindowAutosave.cpp): the manager asks the
  // window about its document.
  void createAutosave();
  // closeEvent while the user's session ends (mitcad#5442): no question;
  // the recovery copy kept, the edit lock released, remote and live work
  // stopped without waiting.
  void closeForSessionEnd(QCloseEvent* event);
  // The timeline marker an open edit restores when it rolled it back
  // (editing a sketch or a feature), else -1: autosave writes that.
  int autosaveMarker() const;
  // Recovery (P8c, files/MainWindowAutosave.cpp): the dialog of the work
  // left to recover (at start-up, or File > Recover Designs), and the
  // document restored from it: modified, as the file it came from.
  void recoverDocuments(bool atStart);
  // Before Save writes over the window's own file (mitcad#5170): true to
  // write it, false for Save As instead, nothing to stop (said, and with
  // `required` as its failure when it is a refusal). The window is still
  // the one that edits the design, and with `compares` (a recovered design,
  // or one whose file no version history compares) the file is what the
  // window knows or what the user chose to overwrite (`consent`); else it
  // asks. Both are looked at again after each question, which may be open
  // for long, so this is called last just before the file is written; what
  // it was then is `consent`'s over().
  std::optional<bool> settleOwnFile(OverwriteConsent& consent, bool compares, VersionRecord* required);
  // The question: `recovered` in a recovered design's words, `compared`
  // whether the file could be read.
  std::optional<bool> askOverwrite(bool recovered, bool compared);
  // The design's own file watched (mitcad#5170, files/MainWindowFileWatch.cpp):
  // a warning when another program changes it. schedule: after what is
  // under way (an open, a save).
  void createFileWatch();
  void scheduleFileWatch();
  void refreshFileWatch();
  // A design a newer MitCad wrote (mitcad#1132, files/MainWindowFiles.cpp),
  // or whose CAM this MitCad could not read (mitcad#2581): what was not
  // read (all, or with a path what saving there drops), the warning on
  // opening it, and the question before Save writes over its file: true to
  // write (nothing to drop, or Save and Drop Them chosen), false for Save
  // As instead, nothing to cancel. An agent's save (MCP) is refused instead
  // of asked. Edit in Place asks the same of the design it writes, without
  // Save As (offerSaveAs false).
  struct FieldsNotRead {
    QStringList newer; // the top-level fields a newer MitCad wrote
    bool cam = false; // the CAM section, which could not be read
    QString camReason; // what is wrong with it, in words
    bool isEmpty() const { return newer.isEmpty() && !cam; }
  };
  static FieldsNotRead fieldsNotRead(const QJsonObject& answer);
  FieldsNotRead unknownFields(const QString& path) const;
  void warnUnknownFields();
  std::optional<bool> askDropUnknownFields(const QString& path);
  std::optional<bool> askDropFieldsNotRead(const FieldsNotRead& fields, const QString& path, bool offerSaveAs);

  // Component libraries (mitcad#64, mitcad#63, files/MainWindowLibraries.cpp).
  void registerLibraryCommands();
  void prepareLibraryMenuActions();
  void logLibraryMenu(QMenu* menu);
  // Insert from Library (mitcad#4070, Browse Components of mitcad#1283
  // before), with the Source Community when `community` (Community
  // Library's); `linked`: opened on a web page's link (mitcad#6182).
  // `piping`: Piping Component's window, with the components for pipes.
  void browseComponents(bool community, const cloudlibrary::LinkedComponent* linked = nullptr, bool piping = false);
  // Insert from Community's window (mitcad#4070, cloud/CommunityInsertDialog.hpp)
  // while MitCad Cloud is on; its choice inserted by insertCommunityPart.
  void insertFromCommunity();
  // Insert from Community (mitcad#2360, cloud/MainWindowCommunityInsert.cpp):
  // the part chosen in Insert from Community's window fetched into the
  // cache of Community parts (forked with `licence`) and inserted into this
  // design linked, as one undo step with its origin, license and
  // attribution in its component's properties. `design`: its path in the
  // publication, "" the first.
  void insertCommunityPart(const community::Publication& publication, const community::Meta& meta,
                           const QString& licence, const QString& design);
  // Open from the Start page's Community (mitcad#2978,
  // cloud/MainWindowCommunityOpen.cpp): the publication fetched into the
  // cache of Community parts as Insert from Community fetches a part (from
  // the cache once there) and its design (`design` its path in the
  // publication, "" the first) opened read-only in a tab of its own, its
  // title saying so; `done` with "" once open, else the failure in words.
  // An edit is refused in words with Copy to My Projects in the message
  // band. Logs "Community publication opened read-only: <title>" and
  // "Community publication: edit refused (read-only)".
  void openCommunityPublication(const community::Publication& publication, const QString& licence,
                                const QString& design, std::function<void(const QString& error)> done);
  bool openCommunityDesign(const QString& path, const QString& title, const QString& ref, const QString& licence,
                           QString& error);
  // This window shows a Community publication opened read-only.
  bool communityReadOnly() const;
  // An edit refused in such a window: the reason with Copy to My Projects
  // in the message band; false for any other message.
  bool showCommunityRefusal(const QString& message);
  // Copy to My Projects of the publication this window shows.
  void copyCommunityPublication();
  // The publication this window shows read-only: its design's file in the
  // cache, its title, its short id and the copy's license.
  struct CommunityOpen {
    QString path;
    QString title;
    QString ref;
    QString licence;
  };
  CommunityOpen m_communityOpen;
  // MitCad links (mitcad#2403, cloud/MainWindowCloudLinks.cpp): a message
  // in words (logged "Cloud link message: …"); what `link_target` answered
  // routed (`ask` false: Don't ask again was chosen): a project of one's
  // own opened at once, someone else's publication in the link's panel, a
  // lesson after its question (mitcad#2459); the
  // working copy with the link's design; a version beside it; someone
  // else's design as a copy; a design read into a tab of its own as an
  // untitled design `name` (this window when it holds an empty untitled
  // one), `commands` run on it first, marked saved when `saved`.
  void linkMessage(const QString& text, bool warning);
  // What became of a link the "Opening … in MitCad" web page handed over
  // (mitcad#2460): `state` (received, opened, cancelled, failed) reported
  // to the link's hand-over id with `link_handoff`, nothing when `handoff`
  // is "" (the link has none, or `target["handoff"]`'s); logged, never
  // shown or retried; `then` after the answer, whatever it was.
  void reportLinkHandoff(const QString& handoff, const QString& state, const std::function<void()>& then = {});
  void confirmLink(const QJsonObject& target, bool ask);
  void openLinkWorkingCopy(const QJsonObject& target);
  void openLinkVersion(const QString& root, const QString& file, const QString& design, int version);
  void openLinkCopy(const QJsonObject& target);
  // A component of the Community library (mitcad#6182): Insert from Library
  // opened on it, over the model (a drawing or the Start page left first).
  void openLinkComponent(const QJsonObject& target);
  bool openLinkDesign(const QString& path, const QString& name, const QJsonArray& commands, bool saved,
                      QString& error);
  bool installLinkDesign(const QString& path, const QString& name, const QJsonArray& commands, bool saved,
                         QString& error);
  // The panel of a link to someone else's publication (mitcad#2459,
  // cloud/CloudLinkPanel.hpp, cloud/MainWindowCloudLinks.cpp): made hidden
  // with the window, a card beside the Projects card (Floating) or a dock
  // below the Projects dock (Docked); shown with `target`'s designs (the
  // Start page left first), answered by Open as Copy (`design`: the
  // chosen one's index) or Cancel (-1), each reported to the hand-over.
  void addCloudLinkCard();
  void dockCloudLinkPanel();
  void showLinkCopyPanel(const QJsonObject& target);
  void answerLinkCopyPanel(int design);
  void setLinkPanelShown(bool shown);
  CloudLinkPanel* m_linkPanel = nullptr;
  QPointer<QWidget> m_linkPanelContainer;
  QJsonObject m_linkPanelTarget; // the link the panel shows, empty none
  // MitCad Cloud tutorial links and courses (mitcad#2401,
  // cloud/MainWindowCloudTutorials.cpp): the lesson of a
  // `mitcad://cloud/tutorial` link (the web browser component offered
  // first when it is missing, then its course installed or brought up to
  // date from the service, signed in first when the download needs it, and
  // the lesson started in an empty design of its own, openTutorialInDesign);
  // the Start page tutorials' Sources › Update part for the courses from
  // MitCad Cloud (`done` with a note in words, "" none).
  void openLinkTutorial(const QJsonObject& target);
  void installLinkCourse(const QJsonObject& target, bool signedInFirst);
  void startLesson(const QString& folder, const QString& page, const QString& title);
  void updateCloudTutorials(const std::function<void(const QString& note)>& done);
  void showLibraryParts();
  void manageLibraries();
  void publishToLibrary();
  // The component Place Component places (mitcad#525,
  // commands/MountCommands.cpp): Insert from Library's choice.
  std::shared_ptr<MountPart> m_mountPart;
  // Options on tool cards (mitcad#2778, MainWindowComponentOptions.cpp):
  // Edit Options' card opened on what `target` names (the Browser's gear
  // and Edit Options…, commands/EditOptionsCommand.hpp), and the options'
  // section of a panel that has them: Edit Options' content
  // (EditOptionsPanel, whose model reads take the card's applied preview
  // back first) and Place Component's options of a configurable part, with
  // its designation and articles (PlacingOptions: a change sets the part's
  // row, standard and values and the preview follows, the pick kept).
  void editComponentOptions(const QJsonObject& target) override;
  void addComponentOptions(CommandPanel& panel, const CommandDef& def);
  // Piping's panel on a placed pipe or fitting (mitcad#7161): whether the
  // occurrence (a path from the root) is one it can edit now, and its edit.
  bool editsPiping(const QString& occurrence) const override;
  void editPiping(const QString& occurrence) override;
  std::shared_ptr<EditOptionsCard> m_optionsCard;

  // Files (U6, MainWindowFiles.cpp): the File menu, import and export.
  void prepareFileMenuActions();
  void addRecentMenu(QMenu* file);
  void logFileMenu(QMenu* file);
  void registerFileCommands();
  // Opens a file as the document after asking about unsaved changes
  // (recent files, drops).
  void openPath(const QString& path);
  // File › Revert (mitcad#6256, files/MainWindowRevert.cpp): whether there
  // is something to revert, the warning (true: Revert was chosen), and the
  // design's file read again into this window in place of its unsaved
  // changes. A file that cannot be read leaves the design as it is.
  RevertState revertState() const;
  bool confirmRevert();
  void revertDocument();
  void readSavedAgain(const QString& path);
  bool loadDesign(const QString& path, QString& error);
  // loadDesign's steps once the design is installed: its autosave and
  // version base, the linked files' messages, the recent designs, its
  // project and remote, BUILD fasteners that touch where the upgrade put
  // them (`touching`, notices; mitcad#6316), unknown fields. A model error
  // out of them is loadDesign's to say (mitcad#4335).
  void finishLoadDesign(const std::optional<rust::Box<Project>>& project, const QString& renamedFrom,
                        const FileContent& content, const QJsonArray& messages, const QJsonArray& unread,
                        const QStringList& layersLeftOut, int upgraded, const QJsonArray& touching, bool mcpOpen);
  // Imports an exchange file into a temporary document, then installs it.
  bool startImportedDocument(const QString& path, QString& error);
  // Import: into the open document (an .f3d design: a new document).
  void importFile();
  bool importPath(const QString& path, bool interactive, QString* error = nullptr);
  bool importCad(const QString& path, double unitMillimetres, QString* error,
                 QJsonObject* imported = nullptr, const QString& structure = QString(),
                 bool repeatedParts = false, std::optional<bool> wrap = std::nullopt, bool toOrigin = false,
                 bool annotations = true);
  // Insert Mesh's Move to origin (mitcad#5435): logs the import_file reply's
  // `to_origin` and the box of the imported bodies after it.
  void logMovedToOrigin(const QString& path, const QJsonObject& imported);
  // A STEP file with an assembly asks how it comes in (mitcad#1274): the
  // import_file `structure` chosen, empty when nothing was asked (another
  // file, no assembly), nothing when cancelled; `repeatedParts` its Find
  // repeated parts box (mitcad#1277); `wrapByDefault` whether import_file
  // would wrap the file in a component of its own (the file_structure
  // query's `wrap`, mitcad#1629); `annotated` whether a STEP file has
  // annotations as data (mitcad#7236), which askStepAnnotations asks about.
  std::optional<QString> askImportStructure(const QString& path, bool* repeatedParts = nullptr,
                                            bool* wrapByDefault = nullptr, bool* annotated = nullptr);
  // Insert Mesh's Convert to solid (mitcad#1082): each mesh body of the
  // import result made a faceted solid; one undo step with the import
  // (`depth`: the undo depth before it) when any converts, and a refused
  // one kept as a mesh body with the reason in the status line.
  void convertInsertedMeshes(const QString& path, const QJsonObject& imported,
                             const MeshInsertChoice& choice, int depth);
  bool importDrawing(const QString& path, bool interactive, QString* error);
  // Insert SVG (mitcad#473): an SVG drawing into a new sketch, or the
  // edited one.
  void insertSvg();
  // Insert SVG's placement (mitcad#5709, GitHub mitcad/Mitcad#1784;
  // files/MainWindowSvgPlace.cpp): once the file is chosen (Insert SVG,
  // File › Import), a panel with the drawing drawn on its plane and a
  // handle at each corner of its box, Scale and Lower left at X and Y
  // following a drag; OK inserts it, Cancel leaves the design as it was.
  // `sketch`: the edited sketch's uid, else a new sketch on one of
  // `planes` (`selectedPlane` and `selectedOccurrence` are what `selected`
  // stands for). False with the reason when the panel cannot open.
  CommandDef svgPlacementCommand();
  bool startSvgPlacement(const QString& file, const QJsonObject& info, const QString& sketch,
                         const QVector<QPair<QString, QString>>& planes, const QJsonValue& selectedPlane,
                         const QString& selectedOccurrence, QString* error);
  // The panel's OK: the drawing inserted as the panel places it, one undo
  // step; false (the panel stays, the reason shown) when the model refused.
  bool insertPlacedSvg(const CommandState& state);
  std::shared_ptr<SvgPlacement> m_svgPlacement;
  // Insert Sheet Parts (mitcad#5795, files/MainWindowSheetParts.cpp): the
  // Sheet Parts tab's Insert Sheet Parts… reads a DXF, DWG or SVG drawing
  // into a source sketch and opens a panel choosing its profiles; OK makes
  // each a component with its sheet part, one undo step with the source
  // sketch, Cancel takes the source sketch away. `readSheetSource` reads
  // the drawing (again) with the panel's reading settings,
  // `takeBackSheetSource` undoes the source sketch as if never made.
  void registerSheetPartsCommands();
  void insertSheetParts();
  bool startSheetParts(const QString& path, QString* error);
  bool readSheetSource(QString* error);
  void takeBackSheetSource();
  CommandDef sheetPartsPanelCommand();
  bool makeSheetParts(const CommandState& state);
  std::shared_ptr<SheetPartsSource> m_sheetParts;
  // Insert Points (mitcad#2232, files/MainWindowFiles.cpp): a .csv, .txt
  // or .dat file's x y coordinates as one spline or as points, an airfoil
  // at its chord and angle of attack, into a new sketch on a plane or the
  // edited one; `interactive` asks the dialog (else the defaults).
  void insertPoints();
  bool importPointFile(const QString& path, bool interactive, QString* error);
  // Insert Board (mitcad#2648, files/MainWindowBoard.cpp): a .kicad_pcb
  // board linked as a component with its footprints' components;
  // `interactive` asks the Insert Board dialog (else the choices made last).
  void registerBoardCommand();
  // Open Designs…, Next Design, Previous Design, Next Tab and Previous Tab
  // (mitcad#4515, files/MainWindowDesignSwitch.cpp): their runs are the
  // document frame's (DocumentFrame::openDesignsList, switchDesign,
  // stepTab).
  void registerDesignSwitchCommands();
  void insertBoard();
  bool importBoard(const QString& path, bool interactive, QString* error);
  void insertMesh();
  void insertDxf();
  // A drop on the 3D view (mitcad#1894, mitcad#2428): its place in the
  // view's logical pixels, and insert_component's `transform` there
  // (dropTransform; null over empty space), worked out at the drop while
  // the model is idle, else at the job's end (placeViewDrop), so that a
  // drop that waits for a command goes where it was dropped even when the
  // camera moved since (mitcad#2527). Empty until it is worked out.
  struct ViewDrop {
    QPointF pixel;
    std::optional<QJsonValue> at;
  };
  void placeViewDrop(ViewDrop& drop);
  // Insert Component: `path` asked for when empty; `at` an
  // insert_component `transform` (a drop's place, mitcad#2428), else the
  // origin.
  void insertComponent(const QString& path = QString(), const QJsonValue& at = QJsonValue());
  // Why `path` cannot be inserted into this design (mitcad#2428): it is
  // this design, or it links it (directly or through other designs), said
  // in words for the message band; empty when it can be. Asked at once, on
  // the window's thread (insertCheckRequest).
  QString insertRefusal(const QString& path);
  // The `link_check` query of a design to insert into this one, which is
  // saved in a file: whether its link is followed, the project's parts
  // folder, and the links back to this design; and what insertRefusal says
  // of its answer.
  QJsonObject insertCheckRequest(const QString& path) const;
  static QString insertRefusalOf(const QString& path, const QJsonObject& check);
  // The rows Insert Component offers for the design file `path`
  // (`link_parts`), read on the model's worker with `stage` in the progress
  // dialog. `whole`: evaluated, for Choose parts… too; else only as far as
  // the rows need it, `bodies` null when not at all (mitcad#6373).
  QJsonObject insertLinkParts(const QString& path, const QString& stage, bool whole);
  // Insert Component of several designs picked at once (mitcad#5090,
  // files/MainWindowFiles.cpp): those insertRefusal refuses skipped and
  // named in the message band; Linked or Copy asked once for those in the
  // project, the outside-link question once for those outside it; a
  // design linked whole with configuration rows asks its row; the whole
  // designs then inserted one after another behind one progress dialog
  // (beginJobBatch) whose Cancel stops the rest, the first at the origin
  // of the active component, each after it beside the ones before
  // (placeBesideInserted), all of it one undo step ("Insert 3
  // components"). One design left: insertComponent. `at`: the first
  // design's insert_component `transform` (a drop of several designs from
  // the Projects panel, mitcad#5418), else the origin; the others beside it.
  void insertComponents(const QStringList& paths, const QJsonValue& at = QJsonValue());
  // An occurrence just inserted moved along X beside what came in before
  // it (`right`: the largest X so far, in the design's coordinates, kept
  // up), `kImportGapMm` apart; `what` and `name` for the log.
  void placeBesideInserted(const QString& occurrence, std::optional<double>& right, const QString& what,
                           const QString& name);
  // A design of the Projects panel dragged onto the 3D view (mitcad#2428,
  // files/MainWindowFiles.cpp): whether the view is under the global point
  // (not a card or panel over it, not the Start page), and the drop there:
  // refused at once when insertRefusal says so (asked when the model is
  // idle; while a job computes it, Insert Component asks when it comes
  // in), else inserted through Insert Component at the face under the
  // drop, as dropped files are (ViewDrop), waiting while a command is open
  // (Arrival::project). Several designs selected in the panel and dropped
  // together (mitcad#5418): insertComponents with the drop's place, the
  // dragged design (the first) there and the others beside it; a single
  // design is refused at once as before, several are each checked there.
  bool viewTakesProjectDesign(const QPoint& global) const;
  void dropProjectDesigns(const QStringList& paths, const QPoint& global);
  void insertDroppedDesigns(const QStringList& paths, const std::optional<ViewDrop>& drop);
  // insert_component's `transform` for a drop at a place of the view
  // (mitcad#1894): at the point of the face there, its Z along the face's
  // normal, in the active component's coordinates; null over empty space.
  QJsonValue dropTransform(const QPointF& onView);
  void insertOpenDesign();
  // Insert › Component from Web (mitcad#1579, webbrowser/MainWindowComponentWeb.cpp):
  // the command where Qt WebEngine is built in, its window (one per design
  // window, ended with it), and a downloaded file brought in: a component of
  // this design, named and numbered from the file's name and placed with
  // Move, or a design of another format opened as File › Open opens it.
  void registerComponentWebCommand();
  void openComponentBrowser();
  // A download the browser hands over (ComponentBrowserHost::importDownload):
  // brought in at once from Idle or beside a command that changes nothing
  // in the design, else kept until the open command closes (mitcad#2281,
  // files/MainWindowArrivals.cpp).
  WebImportResult importWebDownload(const QString& path, WebFileKind kind, QString* note);
  // The insert itself: a component of this design named and numbered from
  // the file, Move to start on it; false with the reason in `error`.
  bool insertWebDownload(const QString& path, QString* error);
  // Move on the last download brought in (mitcad#1839): started once from
  // the event loop, so that the files a zip's Import brings in one after
  // another all come in first and Move starts once, on the last; beside an
  // inspection it waits until that closes (m_webMoveWaits, mitcad#2281).
  void startWebDownloadMove();
  bool m_webImporting = false;
  bool m_webMovePending = false;
  // The next download opens Mount Component on it instead of Move
  // (mitcad#4374, openComponentWebForMount).
  bool m_webMountNext = false;
  // A component brought in for Mount Component (mitcad#4533): its box's
  // centre moved to the view's middle, and isolated while it has no mount
  // setup (m_mountIsolated: endMountIsolation shows the rest again).
  void arriveForMount(const QString& component, const QString& occurrence, const QString& path);
  bool m_mountIsolated = false;
  // The occurrence isolated for its mount setup, and what was isolated
  // before (the user's own isolation, which comes back; mitcad#7326). Another
  // component asked for takes its place.
  void isolateForMount(const QString& component, const QString& path);
  QString m_mountIsolatedPath;
  Selection m_mountIsolationBefore;
  // The view for the mount face (mitcad#7326, build/MainWindowMountView.cpp):
  // the occurrence it shows (empty: none) and the camera it goes back to.
  // logMountView says once, when the view has come to rest, what it shows,
  // measured from the camera, for UI tests.
  void logMountView();
  QString m_mountShown;
  std::optional<CameraState> m_mountViewBefore;
  std::optional<PickFaceView> m_mountPickView;
  Bnd_Box m_mountPickBox;
  bool m_mountViewToLog = false;
  // Says in the message band why the rest of the design is hidden and until
  // when (mitcad#6698), after the panel's own prompt, which the panel keeps;
  // nothing while the mount isolates nothing. `path`: the component's
  // occurrence path.
  // `kept`: a warning told with it, which it would cover else (mitcad#7715).
  void showMountIsolationHint(const QString& path, const QString& kept = QString());
  bool m_webMoveWaits = false;
  QString m_webMoveComponent;
  QString m_webMoveOccurrence;
  QString m_webMoveName;
  // The hidden parents its insert showed, said again when Move starts on it
  // (mitcad#1995).
  QString m_webMoveNote;
  // The undo depth before its insert and the insert's undo label
  // (`Insert <file>`): Move's OK joins the placement to that step
  // (mitcad#5477).
  int m_webMoveDepth = -1;
  QString m_webMoveLabel;
  // A download that is its component's first occurrence (mitcad#5831, the
  // insert's or create_component's `first`), grounded as the base once it
  // is placed (groundWebBase): after Move's OK or Cancel, or at once when
  // Move does not start on it; not one brought in for Mount Component.
  struct WebBase {
    QString occurrence;
    QString label;
    int insertDepth = -1;
    QString design; // designId(): another design meanwhile grounds nothing
    // The preference Ground first component grounded it with its insert
    // (mitcad#6175), until freeWebBase frees it for Move.
    bool grounded = false;
  };
  std::optional<WebBase> m_webBase;
  void groundWebBase();
  // Before Move starts on a base the preference grounded (mitcad#6175):
  // freed in the insert's undo step, as the placement of a grounded
  // occurrence does not join that step; groundWebBase grounds it again.
  void freeWebBase();
  // Move/Copy's OK on a download (mitcad#5477): the Move taken back and
  // where it moved the occurrence kept as its own placement
  // (`set_occurrence_transform`), one undo step with the insert, as Paste
  // does; a Move that is not of the new occurrence alone, or a placement
  // the model refuses (a grounded occurrence), keeps the Move.
  struct WebPlacement {
    QString occurrence;
    QString name;
    QString label;
    int insertDepth = -1;
    int startDepth = 0;
    QStringList featuresBefore;
  };
  void placeWebDownload(const WebPlacement& placement);
  // The timeline's feature uids.
  QStringList webTimelineFeatures() const;
  QPointer<QDialog> m_componentBrowser;
  // Work that arrives while a command is open (mitcad#2281,
  // files/MainWindowArrivals.cpp, docs/ui-conventions.md "Work that arrives
  // while a command is open"): a Component from Web download, or files
  // dropped on the window, come in at once from Idle (Now) and beside a
  // command that changes nothing in the design (Beside:
  // CommandDef::changesNoDesign, Measure), which stays open and checks its
  // picks again; while a command that changes the design, a sketch or
  // Create Sketch's plane pick is open they wait (Wait), said in words, and
  // come in when it closes, in the order they arrived (a download as a copy
  // of its own, kept until then). A design closed first drops them, said.
  enum class ArrivalGate { Now, Beside, Wait };
  ArrivalGate arrivalGate() const;
  // What they wait for, as the note names it: the command's name, "the
  // sketch", Create Sketch.
  QString arrivalWaitsFor() const;
  struct Arrival {
    QStringList paths;  // the download's kept copy, or the files dropped
    QString folder;     // the copy's folder (a download), removed once it came in
    bool web = false;   // a download (else a drop)
    std::optional<ViewDrop> drop; // a drop's place on the view, placed at the drop (mitcad#2527)
    QString waitedFor;  // what it waited for (empty: only for the model or those before it)
    bool project = false; // a design of the Projects panel, inserted with Insert Component (mitcad#2428)
  };
  QList<Arrival> m_arrivals;
  // The kept copies' folders (WebDownloadFolders), while any waits.
  std::shared_ptr<WebDownloadFolders> m_arrivalFolders;
  bool m_arrivalsScheduled = false;
  bool m_arrivalsRunning = false;
  // An insert beside an open inspection: canChangeModel lets it change the
  // design.
  bool m_insertingBeside = false;
  WebImportResult keepWebArrival(const QString& path, ArrivalGate gate, QString* note);
  // The note of the downloads waiting now (the browser's, under its page).
  QString waitingWebNote() const;
  void scheduleArrivals();
  // Designs dropped from the Projects panel while a job computes the model:
  // that they come in after it, in the message band (mitcad#6373).
  void sayDropWaitsForModel(const QStringList& paths);
  void takeArrivals();
  void bringIn(const Arrival& arrival, ArrivalGate gate);
  void bringInBeside(const QString& what, const std::function<void()>& insert);
  // The browser's note under its page, when its window is open.
  void showWebNote(const QString& note, bool warning);
  // Arrivals and a waiting Move go on when the window can take them again
  // (updateModeBanner: after every change of mode).
  void followArrivals();
  // The design they waited for goes (another document in this window, or
  // the window closing): they are dropped and it is said.
  void dropArrivals(bool closing);
  // Files dropped on the window (openDropped) by the gate: as from Idle, at
  // once beside an inspection, or waiting.
  void arriveDropped(const QStringList& paths, const std::optional<ViewDrop>& drop);
  // A design dragged from the Projects panel onto the view (mitcad#2428):
  // inserted now from Idle, else kept until the open command, an
  // inspection too, closes.
  void arriveProjectDesign(const Arrival& arrival);
  void openDroppedNow(const QStringList& paths, const std::optional<ViewDrop>& drop);
  // The web browser component (CEF and the module, BrowserComponent.hpp):
  // the installed one's window, the first download (asked once, with its
  // size), and the check for a newer one of this MitCad's interface.
  bool showComponentBrowser(const BrowserComponentInfo& component);
  // Whether the component's browser may start in this process
  // (mitcad#2802, BrowserWindowsVersion.hpp): false after telling the user
  // why, in a dialog titled `title`, where its start would end MitCad.
  bool browserMayStartHere(const QString& title);
  // The installed component of this MitCad's interface handed to `then`
  // (Component from Web, the tutorials' pane, mitcad#2012), or downloaded
  // first when the user agrees: `title` the dialogs' title, `question` the
  // download's question with the CEF version (%1) and the size (%2). `then`
  // answers whether it used the component (a newer one is then fetched in
  // the background).
  void withBrowserComponent(const QString& title, const QString& question,
                            const std::function<bool(const BrowserComponentInfo&)>& then);
  void downloadBrowserComponent(const QString& why, const QString& title, const QString& question,
                                const std::function<bool(const BrowserComponentInfo&)>& then);
  void updateBrowserComponent(const BrowserComponentInfo& component);
  // Tutorials with an installed component too old to show them safely
  // (mitcad#2842): the verified update started at once, its outcome told
  // with `lead` (why the tutorial does not open) first: the newer one,
  // asked for with its size, downloaded, verified and installed for the
  // next start, then a restart offered; nothing newer published; the check
  // or download failed. The old component stays refused for tutorials.
  void replaceTutorialBrowserComponent(const BrowserComponentInfo& component, const QString& lead);
  // A newer component is installed for the next start: restart now?
  void offerRestartForBrowserComponent(const QString& title);
  QPointer<QObject> m_browserDownload;
  // In-app tutorials (mitcad#2012, tutorials/MainWindowGuide.cpp,
  // docs/tutorials.md): the guide step shown in this window, one engine for
  // a tutorial page's bridge (window.mitcad) and live MCP's ui_guide; Help ›
  // Leave Tutorial. trigger() refuses the commands its step does not allow,
  // onCommandFinished() and the actions run complete its step.
  void registerTutorialCommands();
  // Starts the step of `json` (GuideStep), replacing one shown: false with
  // the reason when it is not one or names a command MitCad does not have.
  bool startGuideStep(const QJsonObject& json, QString* error);
  // Ends the step shown and the tutorial (its pane).
  void leaveTutorial();
  // The step's target in this window's coordinates; null when not shown.
  QRect guideTargetRect(const GuideStep& step) const;
  // Whether a press at `global` (on the screen) on `widget` is on the Show
  // eye of the Browser row the step's Browser target names (mitcad#3802,
  // GuideHost::browserTargetEye): `widget` the Browser's rows, the row the
  // one guideTargetRect outlines, the eye where the Browser's click finds it.
  bool guideBrowserEyeAt(const GuideStep& step, const QWidget* widget, const QPoint& global) const;
  // The names a guide step may give the plane or face `item` a sketch goes
  // on (mitcad#2440, GuideStep::planeMatches): "xy" (an origin plane), a
  // construction plane's uid and name, "face" and the face's reference;
  // in `shown` the one for the log and the events.
  QStringList guidePlaneNames(const SelectionItem& item, QString* shown) const;
  // Whether the step shown lets a sketch be made on `item` (createSketchOnPick):
  // a step on another plane holds it back with its note.
  bool guideAllowsPlane(const SelectionItem& item);
  // A guide step's exact entity in this window's design (mitcad#3254,
  // TutorialGuide's GuideHost::findEntity): its owner resolved (a sketch's
  // or a body's uid, or its name as the Browser shows it, in the
  // occurrence's component first), its occurrence (none given: where the
  // design shows the owner, as a pick of it has it), the item, its shape
  // placed by its occurrence, and its place in the view in the window's
  // coordinates.
  // False when the design has no such entity.
  bool findGuideEntity(const GuideEntity& entity, GuideEntity* resolved, QRect* place) const;
  // Where `shape` is in the view, in the view's coordinates: the bounds of
  // its edges' and vertices' places on the screen, at least a few pixels
  // across, cut to the view; null when the view does not show it.
  QRect guideShapePlace(const TopoDS_Shape& shape) const;
  // The step's entity's shape read last, kept while the item and the
  // document's revision stay the same (the guide looks it up each tick).
  struct GuideEntityShape {
    SelectionItem item;
    qint64 revision = -1;
    TopoDS_Shape shape;
  };
  mutable GuideEntityShape m_guideEntityShape;
  TutorialGuide* m_guide = nullptr;
  // The interactive tool on (mitcad#3253, tutorials/MainWindowGuide.cpp):
  // the open command's panel, Create Sketch waiting for its plane, a 2D or
  // 3D sketch's drawing tool or a drawing's tool, by its command id;
  // "selection" (kGuideSelectionTool) when none is on; empty for a sketch's
  // tool no command started (Paste, an edit's own).
  QString guideTool() const;
  // The tool on compared with the one reported last: a change is logged
  // ("Active tool: <now>, after <before> (<outcome>)") and goes to the
  // guide with `outcome`, how the one before ended (commit, cancel, ended).
  // Called where the tool changes (a panel opened or closed, a sketch's or
  // a drawing's tool changed) and at each tick of a guide step for any
  // other change.
  void noteGuideTool(const QString& outcome);
  // noteGuideTool("ended") once the current input has been handled: a tool
  // started again from its own button (stopped, then started) is no change.
  void noteGuideToolLater();
  QString m_guideTool = QStringLiteral("selection");
  // The tutorial pane (tutorials/MainWindowTutorials.cpp): a tutorial
  // package's pages on the web browser component (downloaded first when it
  // is missing), docked at the left in both chrome styles; `folder` is the
  // package's, whose pages alone get the bridge window.mitcad, `page` the
  // one shown first.
  //
  // Help › Tutorials… (mitcad#2346): the Start page's tutorials
  // (tutorials/TutorialChoice.hpp), shown in its centre, the page shown;
  // the one started there (openListedTutorial) installed (or updated) into
  // the user's data folder, checked against its oldest MitCad, and opened
  // in the pane.
  void showTutorials();
  void openListedTutorial(const QString& url, const QJsonObject& tutorial);
  // Whether the tutorial `id` ("title") runs on this MitCad (its
  // min_mitcad `oldest`); else said in words (mitcad#2012, mitcad#2401).
  bool tutorialRunsHere(const QString& id, const QString& title, const QString& oldest);
  // A lesson of a course from MitCad Cloud chosen on the Start page
  // (mitcad#2401): installed already in `folder` (its first page `page`,
  // its manifest `tutorial`, its course's id `course`), checked against its
  // oldest MitCad and opened as openTutorialInDesign does.
  void openCloudLesson(const QString& folder, const QString& page, const QJsonObject& tutorial,
                       const QString& course);
  // The pane opened in a design of the tutorial's own (mitcad#2168,
  // mitcad#2615), never over the user's design: the empty untitled design of
  // this window (the Start page's, which is left for it), or else a new
  // design (New Design: a new window, or this one after its unsaved-changes
  // question; cancelled, no tutorial).
  void openTutorialInDesign(const QString& folder, const QString& page, const QString& title);
  // The component is had first (mitcad#2311: a declined download opens no
  // new design), then the design chosen as above.
  bool showTutorialInDesign(const BrowserComponentInfo& component, const QString& folder, const QString& page,
                            const QString& title);
  // withBrowserComponent with the tutorials' title and download question.
  void withTutorialComponent(const std::function<bool(const BrowserComponentInfo&)>& then);
  bool showTutorialPane(const BrowserComponentInfo& component, const QString& folder, const QString& page,
                        const QString& title);
  // Whether the installed tutorial in `folder` may open in the component's
  // browser (mitcad#2679, tutorialrules::tutorialOpening): one from another
  // source than MitCad's own only without WebGL in software, and then with
  // the browser's sandbox or from a source the user trusts. A listed source
  // or an installed course from MitCad Cloud that is not trusted yet is
  // asked about once (the warning, confirmTutorialTrust); false after
  // telling the user why, or when they did not trust it. Logged once per
  // tutorial and call.
  bool tutorialMayOpen(const BrowserComponentInfo& component, const QString& folder);
  void ensureTutorialPane();
  bool tutorialOpen() const;
  void closeTutorialPane();
  // A call of window.mitcad (docs/tutorials.md "The bridge"): the answer's
  // JSON, or false with the reason.
  bool tutorialBridgeCall(const QString& request, QString* answer, QString* error);
  // The open panel's inputs as a tutorial page reads them (mitcad#3862,
  // CommandSession::tutorialState): null with no panel open or while the
  // window does not hold the tutorial's own design (mitcad#2615).
  QJsonValue tutorialPanel() const;
  // A guide step with holdCommit holds the panel's OK (mitcad#3862,
  // CommandHost::commitHeld): the attempt goes to the step.
  bool commitHeld(const CommandSession& session) override;
  QPointer<QWidget> m_tutorialContainer; // its dock or card, made once
  QWidget* m_tutorialPane = nullptr;      // the dock's or card's content
  QLabel* m_tutorialTitle = nullptr;
  QPointer<QWidget> m_tutorialPageWidget; // the page shown, null when none
  TutorialPage* m_tutorialPage = nullptr; // the same object, while it lives
  QString m_tutorialFolder;
  // What its progress and its starting designs' copies are kept by: its
  // course and its id (mitcad#2680, tutorialKey).
  QString m_tutorialKey;
  // The tutorial's own design (mitcad#2615): the document the pane was
  // opened over or a starting design opened into (its m_mcpDocumentId). The
  // bridge reads no other design: another design opened in this window
  // closes the pane (tutorialDesignInstalled, from installDocument).
  QString m_tutorialDocumentId;
  QString m_tutorialOpening;       // the copy of a starting design being opened
  int m_tutorialDesignsOpened = 0; // open_design calls of this pane
  QLabel* m_tutorialSource = nullptr; // where the tutorial comes from, under its title
  // Whether it comes from MitCad's public repository of tutorials: another
  // source's steps (a course from MitCad Cloud's too) show no outward
  // command (guideCommandOutward). Not the user's trust in a source
  // (mitcad#2679), which only lets a tutorial open without the sandbox.
  bool m_tutorialTrusted = false;
  void tutorialDesignInstalled(const QString& path);
  // open_design's copy opened in this window, replacing the tutorial's
  // design after the unsaved-changes question (never in a new window).
  void openTutorialDesign(const QString& target);
  // A link to the web the user clicked in a tutorial's page (mitcad#2615):
  // opened in the system's browser after the user's yes, which names the
  // site.
  void openTutorialWebLink(const QUrl& url);
  bool m_tutorialLinkAsked = false; // a question about a link is shown
  // Where the pane is (mitcad#2367, window.mitcad.place): the left column
  // as a tutorial opens, the right column, or centred over the view (the
  // view's picks held meanwhile). Floating: the card's anchor; Docked: the
  // dock's area, or floating centred over the window. The move animates
  // (PaneMotion.hpp) unless the system asks for reduced motion or `animate`
  // is false; "Tutorial: pane placed <place> (animated 250 ms|at once) at
  // x,y wxh in the window wxh, its middle at <n>% of the window's width,
  // <n>% of its width wide" is logged where it ends.
  void placeTutorialPane(TutorialPlace place, bool animate);
  // Floating: the width of the pane's card at the left or the right, 360 px;
  // beside an open drawing narrower where the window is small (mitcad#7743).
  int tutorialCardWidth(int viewWidth) const;
  // The view's width a card at the right leaves an open drawing at least: the
  // Drawings card's column and as much again, else the card stands under the
  // Drawings card (FloatingLayout::Sizing::leastBeside); 0 with none open.
  int tutorialLeastBeside() const;
  // Docked: the dock docked at the left or the right, as wide as
  // ensureTutorialPane makes it (360 px, never at the cost of the view).
  void dockTutorialPane(QDockWidget* dock, Qt::DockWidgetArea area);
  void logTutorialPlace(const QString& how);
  TutorialPlace m_tutorialPlace = TutorialPlace::Left;
  int m_tutorialMoves = 0; // the moves asked for; a finished one older than the last is not logged
  QPointer<QObject> m_tutorialDockMove; // Docked: the floating dock's move, while it runs
  // Continue of a tutorial in progress (mitcad#2610): the window whose
  // design the tutorial `key` is open in, or was left in while the window
  // still shows that design (closeTutorialPane notes the tutorial and
  // m_mcpDocumentId); null when none. continueTutorial goes on there: the
  // window brought forward, its Start page left, the pane opened again
  // unless it is open still.
  MainWindow* tutorialDesignWindow(const QString& key);
  void continueTutorial(const QString& folder, const QString& page, const QString& title);
  QString m_tutorialLeftKey;
  QString m_tutorialLeftDesign;
  // `rerun`: the options of an .f3d import run again with the items whose
  // deviating results the user keeps (mitcad#379); empty for a new import.
  // `ask`: the import asks its choices (File > Open and Import: an .iam
  // assembly's Parts with their design history, mitcad#507), else takes
  // the ones chosen last (--open, MCP).
  void startF3dImport(const QString& path, const QJsonObject& rerun = QJsonObject(), bool ask = false);
  // While openPath opens a file: its import asks its choices.
  bool m_askImportChoices = false;
  // Design files of other formats (.ipt, .iam, .f3d, .FCStd) into the open
  // design as components (mitcad#1894, files/MainWindowFiles.cpp): each
  // imported by the import process into a design of its own
  // (startF3dImport), then inserted with insert_component as a copy, or
  // saved next to the open design in its project and linked (`linked`);
  // one file after another behind one progress dialog, each after the
  // first placed beside the ones before, the whole import one undo step
  // ("Import part.ipt", "Import 3 files"); their import reports shown at
  // the end, one per file. `at`: the first file's placement (a drop on a
  // face, insert_component's `transform`), else the origin. `linked` only
  // for a saved design in a project with versions.
  void importDesignsIntoDesign(const QStringList& paths, bool linked, const QJsonValue& at = QJsonValue());
  // The batch's next file, or its end.
  void importNextDesign();
  // A file of the batch imported (its design file's text): inserted.
  void insertImportedDesign(const QString& path, const QByteArray& design, const QJsonObject& result);
  // The batch ended: one undo step, the status, the reports. `stopped`:
  // why it ended before its last file (a failed import's error, or the
  // hint of a cancelled one, `cancelled`).
  void finishDesignImport(const QString& stopped, bool cancelled = false);
  std::shared_ptr<DesignImportBatch> m_designImport;
  // Whether the open design has content (the file_structure query's
  // `content`, asked with the file to import): Import asks Where to Import.
  bool designHasContent(const QString& path);
  // Design files of other formats chosen in Import (mitcad#1894): into
  // this design, asked first when it has content or there are several, or
  // each as a new design in a tab of its own.
  bool importDesignFiles(const QStringList& paths);
  // Opens a design file of another format as a new design beside this one
  // (a tab of its own), its import asking its choices; without a window
  // manager, in this window as before.
  void openDesignBeside(const QString& path);
  // The items of an imported .f3d design whose results deviate from the
  // file's (mitcad#379): asked which to keep parametric, and the import run
  // again with them (`options`: those it ran with).
  void offerDeviations(const QString& path, const QJsonObject& result, QJsonObject options);
  // An import opened as the document (mitcad#4670): the file it came from
  // and whether its answer `result` had errors (report::importHadErrors),
  // for Send Feedback's imported file. Logs "Imported from a .<suffix>
  // file, errors <yes|no>".
  void noteImportedFrom(const QString& path, const QJsonObject& result);
  // File › Export; with `sketch` (a sketch's context-menu Export DXF…,
  // mitcad#1963) the dialog starts on that sketch's DXF, named after it.
  void exportFile(const QString& sketch = QString());
  // File › Export's dialog with `items` standing for the selection
  // (mitcad#2298: a context menu's Export… gives the rows selected with
  // its own).
  void exportFileOf(const QString& sketch, const Selection& items);
  // Export Drawing (mitcad#471; files/MainWindowDrawing.cpp): the drawing
  // its dialog lays out is kept in the design and written (mitcad#707).
  void exportDrawing();
  // Drawings kept in the design (mitcad#707; drawings/MainWindowDrawings.cpp):
  // the workspace over the 3D view, made when first needed; the design's
  // name for title blocks; whether one is open; the open drawing follows
  // the model (refreshScene) and goes for a command of the 3D view.
  drawings::DrawingWorkspace* drawingWorkspace();
  QString drawingTitle() const;
  // The model's computed File name follows drawingTitle() (mitcad#6006):
  // told on open, save, Save As, a rename and a move; the name last told,
  // empty for a document not told yet.
  void tellModelFileName();
  QString m_fileNameSent;
  bool drawingOpen() const;
  // A drawing tool is on in the open drawing (Repeat waits, mitcad#4632).
  bool drawingToolOn() const;
  // The 3D mouse while a drawing is open (mitcad#3132, GitHub
  // mitcad/Mitcad#981; drawings/MainWindowDrawings.cpp): its rates pan and
  // zoom the drawing's sheet and the 3D view under it keeps still; with no
  // drawing open they move the 3D view as before and the sheet keeps
  // still. The cap's deflection goes to the view it moves (the wheel
  // ignored during a motion). A button's command in a drawing
  // (spaceMouseSheetCommand): Fit fits the sheet, the commands that orient
  // the 3D view do nothing ("3D mouse: <command> does nothing in a
  // drawing"); true when handled here, false when it runs as outside a
  // drawing.
  void moveBySpaceMouse(const SpaceMouseRates& rates);
  void spaceMouseDeflection(bool deflected);
  bool spaceMouseCommandInDrawing(const QString& id);
  // The toolbar panel's workspace selector (Ribbon::workspaceRequested,
  // mitcad#1990): DRAWING opens the design's drawing (one of them from a
  // menu when it has several, with Create Drawing… after them; Create
  // Drawing's dialog when it has none); RENDER shows the Render tab with
  // the rendered view on (setRenderWorkspace); DESIGN or MAKE closes the
  // drawing open or leaves Render. Logs "Workspace MAKE: the drawing
  // closed".
  void requestWorkspace(const QString& workspace);
  // The Render workspace on (its tab, the rendered view on) or off (Design's
  // tabs, the view mode of before). Logs "Workspace RENDER: the rendered
  // view on" (or "not available" without the render worker) and "Workspace
  // RENDER left: the rendered view off".
  void setRenderWorkspace(bool on);
  // The rendered view turned on while the Render workspace is open and the
  // view mode of before back when it closes (setRenderWorkspace: the
  // workspace selector's Render in both layouts, mitcad#2082).
  void holdRenderedView(bool on);
  bool m_renderedBeforeRender = false;
  bool m_renderedViewHeld = false;
  // File › Print… hidden while the File menu is open with nothing to print
  // (buildMenuBar, mitcad#1990).
  bool m_printHiddenInMenu = false;
  // The drawing tools and Close Drawing as commands (drawing.*), on the
  // ribbon's DRAWING tab (mitcad#1008).
  void registerDrawingCommands();
  // The CUT SHEET tab's entries that are not its commands (mitcad#1008):
  // Close Drawing, the DXF and SVG exports and the labels' check box.
  void addDrawingRibbonExtras();
  // The Model tab's ribbon (mitcad#5348, MainWindowDrafting.cpp): the 2D
  // drafting commands as commands (drafting.*) of the DRAFTING tab, its
  // Layers group's Current Layer menu, and that tab in the DRAWING tab's
  // place while the Model tab shows the model space.
  void registerDraftingCommands();
  // The Symbol Library (mitcad#6225, symbols/MainWindowSymbols.cpp;
  // app/COMMANDS.md "The Symbol Library"): Add Symbol's card and the quick
  // search, which put a symbol on the pointer in the open sketch or
  // drawing; Export as Symbol's card on its selection; Update from Library;
  // and the Symbol Library window. The cards close with the sketch or the
  // drawing they are for (followSymbolCards).
  void registerSymbolCommands();
  enum class SymbolPlace { None, Sketch, Drawing };
  SymbolPlace symbolPlace() const;
  // The sketch or the drawing the cards are for, with `space` the
  // drawing's sheet or its Model tab too; empty for none.
  QString symbolSubject(bool space) const;
  QRect symbolArea() const; // the free part of the view, global
  QJsonObject symbolQuery(const QJsonObject& request) const;
  // The reason in words when it was refused, for the card to show.
  QString runSymbolCommand(const QJsonObject& command, QJsonObject* result);
  void openSymbolBrowser();
  void searchSymbols(const QPoint& global);
  void exportSymbol();
  void updateSymbols();
  void showSymbolLibrary();
  void placeSymbol(const QJsonObject& symbol);
  void followSymbolCards();
  void symbolsChanged();
  void addDraftingRibbonExtras();
  void followDraftingSpace();
  // A drawing opened or closed (mitcad#1008): the ribbon's DRAWING tab
  // alone while one is open, and in the Floating layout no card but the
  // Drawings card (mitcad#1990: the design's drawings and sheets in place
  // of the Browser's); the AppKit frontend keeps the drawing's own bar.
  void updateDrawingChrome();
  // Whether a command is one of an open drawing's (the DRAWING and CUT
  // SHEET tabs'): it does not lead back to the 3D view.
  static bool isDrawingCommand(const CommandDef& def);
  // Whether a command leads from an open drawing back to the 3D view: a
  // feature, a command of a ribbon tab other than the drawing's; not Edit
  // Parameters (mitcad#1582: the table edits the design the drawing shows,
  // over the drawing).
  static bool leavesDrawing(const CommandDef& def);
  // The navigation bar at the bottom of the view (mitcad#1086,
  // MainWindowNavigationBar.cpp): a capsule card at the bottom centre in
  // the Floating layout, in the status bar in the Docked layout; the
  // AppKit frontend has its own (createNativeNavigationBar, mitcad#1099).
  // Shown unless Preferences hides it, and in the Docked layout not while a
  // drawing takes the view (the Floating layout hides it with the other
  // cards then).
  void createNavigationBar();
  void updateNavigationBar();
  NavigationBar* m_navigationBar = nullptr;
  GlassCard* m_navigationCard = nullptr;
  // MitCad's version over the view's lower right (mitcad#1209); it keeps
  // to a drawing's sheet while one is open (updateDrawingChrome).
  VersionWatermark* m_versionWatermark = nullptr;
  // "Pick places:" of the active input's faces, edges, vertices and
  // profiles (MITCAD_LOG_PICKS, for UI tests): logged when the input takes
  // the picks and again once the cards over the view moved
  // (OcctViewer::coveredChanged), as the command's card laid out after its
  // input started may cover a place logged before (mitcad#1086).
  // `again`: a place list after the cards moved, left out when no item can
  // be tried now.
  bool logPickPlaces(SelectFilter filter, bool again = false);
  SelectFilter m_pickPlacesFilter;
  bool m_pickPlacesQueued = false;
  bool m_pickPlacesDeferred = false;
  // Create Sketch's "Pick places:" (logSketchPicks) asked for while the
  // view could not try them (a navigation, such as an unexposed window's
  // fit, not ended): logged once it can (the retry after navigationFinished
  // and viewChanged), not as an empty list.
  bool m_sketchPicksDeferred = false;
  QAction* m_cutLabelsAction = nullptr;
  // Esc (cancel) while a drawing is open and the keyboard is with no other
  // control: the drawing's Esc; false when it is not the drawing's.
  bool escapeDrawing();
  void followDrawing();
  // The open drawing closed, back to the 3D view; true without one. False
  // when the user keeps editing its title block, whose changes would be lost
  // (DrawingWorkspace::leaveDrawing, mitcad#6417): what was asked for then
  // does not go on.
  [[nodiscard]] bool leaveDrawing();
  // Before the design is closed, replaced or saved for either: the changes
  // of a drawing's title block being edited, which the design does not have
  // yet, are asked about (mitcad#6418); false when the user keeps editing.
  [[nodiscard]] bool mayDropTitleBlock();
  // Whether there are such changes, nothing asked: what reads the design's
  // file again by itself then leaves the design as it is.
  bool titleBlockChanged() const;
  // The edits held on Edit Parameters' Form tab (mitcad#6708,
  // MainWindowParameterEdits.cpp) asked about before a command that needs
  // the design, or before it is saved, closed or replaced: false when they
  // stay held and what was asked for does not go on. `applied`: whether the
  // answer applied them.
  [[nodiscard]] bool settleHeldParameters(bool* applied = nullptr);
  // Whether a command needs the design, or shows or writes it: not the
  // view's commands, Preferences and the libraries, a file opened beside
  // this one, nor Edit Parameters itself.
  static bool needsHeldParameters(const CommandDef& def);
  // The Design sketch editor on the drawing sheet (mitcad#5845,
  // drawings/MainWindowDrawingSketch.cpp, drawings/DrawingSketchEditor.hpp):
  // a drawing sketch opened on the sheet is edited by a sketch controller of
  // the sheet's, with the Sketch tab on the ribbon beside the Drawing tab
  // and the Sketch Palette beside the sheet; the window's sketch commands go
  // to it while it is open (SketchController::routeCommandsTo), those a
  // drawing sketch takes (sheetSketchCommand). Finish Sketch and Cancel
  // Sketch finish and cancel the drawing sketch as the drawing's own do.
  void openSheetSketch(const QString& drawing, int view, int sketch);
  void closeSheetSketch();
  bool sheetSketchOpen() const;
  // The button is down on the open drawing sketch's geometry; and the scene
  // is refreshed for a step of such a drag (mitcad#6875), not after another
  // command that came meanwhile (SketchController::refreshingHeldDrag).
  bool sheetSketchHeld() const;
  bool sheetSketchDragStep() const;
  static bool sheetSketchCommand(const QString& id);
  // Whether `key` starts a sketch command the open drawing sketch takes
  // now (mitcad#6318): the sheet leaves it to the command's action.
  bool sheetSketchKey(const QKeySequence& key) const;
  // After a refresh: the sketch and the view's map read again.
  void followSheetSketch();
  // Before model commands run from outside the open drawing sketch
  // (mitcad#6820): one that is not the sketch's own finishes it first
  // (DrawingWorkspace::beforeCommands). Not while a command's panel runs
  // over the sketch, whose work it is part of.
  void finishSheetSketchFor(const QJsonArray& commands);
  // A sketch command's panel over the open drawing sketch (mitcad#6318:
  // Offset, Mirror, Sketch Fillet, …), as sketch mode runs one: the panel
  // takes the Sketch Palette's place beside the sheet, the sheet's clicks
  // are its picks, and the palette comes back when it closes.
  // m_commandInSketch is set for its time too; commandSketch() is the
  // sketch the running command edits, the sheet's or sketch mode's.
  void beginSheetCommand();
  void showSheetCommandPage(QWidget* page, const QWidget* panel);
  void endSheetCommand();
  sketch::SketchController* commandSketch() const;
  // The points and curves of the drawing sketch the panel's inputs hold,
  // which the sheet draws selected.
  Selection sheetCommandPicks() const;
  bool m_commandOnSheet = false;
  QPointer<QWidget> m_sheetPaletteScroll;
  QPointer<QWidget> m_sheetPaletteFinish;
  // The window's destructor: the editor and its palette go while the window
  // and the sheet still are.
  void releaseSheetSketch();
  drawings::DrawingSketchEditor* m_sheetSketch = nullptr;
  sketch::SketchPalette* m_sheetPalette = nullptr;
  drawings::DrawingWorkspace* m_drawingWorkspace = nullptr;
  QString m_drawingDesign; // the design the open drawing is of (designId)
  // The Drawing workspace's Drawings card (mitcad#1990,
  // drawings/DrawingsPanel): the design's drawings and their sheets in the
  // left column in place of the Browser's card while a drawing is open
  // (updateDrawingChrome), following the model (followDrawing), the sheet
  // shown and, with each sheet's frame, title block, views and annotations
  // (mitcad#2620), the selection on the sheet. In the Docked layout the
  // same list is the Drawings dock under the Browser, shown while a
  // drawing is open (updateDrawingDocks).
  void addDrawingsCard();
  void refreshDrawingsCard();
  // The cards an open drawing keeps (FloatingLayout::showOnlyCards): the
  // Drawings card, the Chat card as Chat has it (mitcad#3645, GitHub
  // mitcad/Mitcad#1239) and an open tutorial's card (mitcad#7743).
  QStringList drawingCards() const;
  GlassCard* m_drawingsCard = nullptr;
  QDockWidget* m_drawingsDock = nullptr;
  drawings::DrawingsPanel* m_drawingsPanel = nullptr;
  // 3D Print (mitcad#13, mitcad#234; files/MainWindowPrint.cpp): a panel of
  // the bodies to send, picked in the view, and the format, refinement and
  // slicer; OK writes the files and starts the slicer (sendToSlicer: false
  // when the files could not be written).
  CommandDef print3dCommand();
  // Printers… and Processes… (mitcad#655, mitcad#1135): the Make tab's 3D
  // Print group's commands after Send to Slicer that open the Printers and
  // the Processes managers.
  CommandDef printersCommand();
  CommandDef processesCommand();
  // Plates… (mitcad#1050, files/MainWindowPlates.cpp): the Make tab's 3D
  // Print group's panel of the design's print plates (the list with Add
  // Plate and Delete Plate, bodies picked in the view put on the chosen
  // plate, each item's count, Spiral Vase and the plate's settings in the
  // settings form), the chosen plate drawn beside the design
  // (showPlateView, empty: none); printPlateCount is the design's plates
  // (0 on a refusal), which Send to Slicer sends; while a job computes the
  // model, the count last read (m_printPlatesSeen): its panel's Send the
  // Design's Plates asks it on every refresh, and a read then would stop
  // the bed plan in the background (mitcad#1121, mitcad#1219).
  CommandDef platesCommand();
  void showPlateView(const QString& plate);
  int printPlateCount() const;
  mutable int m_printPlatesSeen = 0;
  QString m_plateViewLogged;
  // File › Print… (mitcad#1089; printing/MainWindowPaperPrint.cpp): what it
  // prints now (the Cut List or Bill of Materials window, the open drawing
  // or cut sheet, the open sketch), its command `file.print`, the printing,
  // and the log line of what it prints when that changes ("Print
  // available: sketch Sketch1", "Print available: nothing").
  enum class PrintTarget { None, Lists, Drawing, CutSheet, Sketch };
  PrintTarget printTarget() const;
  CommandDef paperPrintCommand();
  void printCurrent();
  void logPrintTarget();
  QString m_loggedPrintTarget;
  // A drawing's sheets on the system's printer (mitcad#4756;
  // printing/MainWindowDraftPlot.cpp): `sheets` (from 0; every sheet when
  // empty) as Export Drawing writes them with their plot settings, each on
  // a page of its plot's paper, one fitted to its paper within the
  // printable area. `plot`: asked by the drafting command Plot (logged and
  // said as plotted), else File › Print.
  void printDrawingSheets(const QList<int>& sheets, bool plot);
  // The drawing workspace's Plot (plotRequested) to printDrawingSheets,
  // once the command line's response is handled.
  void connectDraftPlot();
  // U, Undo and Redo typed on the drafting command line (mitcad#5228,
  // drawings/MainWindowDraftUndo.cpp): the window's Undo that many times,
  // or its Redo, once the command line's response is handled.
  void connectDraftUndo();

  // The drafting command line's external references (mitcad#5215;
  // files/MainWindowFiles.cpp): Open Reference's file opened in a tab of
  // its own (a tab opened from it brought forward), and the drawing files
  // open with changes not saved given to Edit Reference, which refuses
  // them.
  void connectDraftReferences();
  void openReferenceFile(const QString& file);
  QStringList unsavedDrawingFiles() const;
  // File › Drawing Book… (mitcad#2448; printing/MainWindowDrawingBook.cpp):
  // the drawings of the design and of its linked designs chosen and put in
  // order (drawings/DrawingBookDialog), kept with the design, and printed
  // as one job with the optional cover page first.
  CommandDef drawingBookCommand();
  void editDrawingBook();
  void printDrawingBook();
  // The system's print dialog for a drawing's sheets or a drawing book's
  // pages (mitcad#4582; printing/MainWindowPaperPrint.cpp): when the paper
  // it leaves would print sheets scaled (printing::scaledSheets), a
  // question with their scale before anything is printed: Change Paper…
  // (the default) opens the print dialog again, Fit to Paper prints them
  // scaled, Cancel prints nothing. False when cancelled.
  bool askSheetPrinter(QPrinter& printer, const QList<printing::PrintPicture>& sheets);
  // `whole`: the occurrences selected as components when the panel
  // started (paths of uids), each sent whole as one 3MF object (mitcad#856).
  // `bedFaces`: the print bed faces chosen for 3MF pieces with several
  // (mitcad#857): a piece not chosen for yet is asked about (the panel's
  // `bed_face` input and its marks), and the send waits for the choice
  // (false).
  // `references`: the rows of the wings that the panel's bodies started
  // without (printStartReferences), told with the export's warnings.
  bool sendToSlicer(const CommandState& state, const QStringList& whole = {},
                    PrintBedChoices* bedFaces = nullptr, const QJsonArray& references = {});
  // Send to Slicer's Filament changes (mitcad#1643,
  // files/MainWindowFilamentChanges.cpp): the section's inputs (shown with
  // 3MF, `threeMf`); the design's schedule as the `filament_changes` query
  // lists it (read again after a model change, the last one while a job
  // computes), a row's place and what happens there in words; Filament
  // Change (FilamentChangeDialog) on a row (-1 a new change, -2 a new
  // pause; `here` a plane or face picked: a new change at it); the whole
  // schedule set, one undo step (refused: why, in the dialog or the status
  // bar); the dialog's To Object (mitcad#1800): the view's picks given to
  // it through the panel's `change_at` input that the panel does not draw
  // (`m_filamentChangePicking` while it wants them), a plane or face picked
  // there with the height it gives (`filamentTrialPlace`, the query's
  // `trial`); the view's print colours and rings while the panel is open
  // (`bodies` sent, `shown` with 3MF), cleared at its end; Filament Change
  // Here… of the context menu, which opens the panel and, when it shows,
  // Filament Change with the plane or face picked.
  std::vector<InputDef> filamentChangeInputs(const std::function<bool(const CommandState&)>& threeMf);
  QJsonObject filamentChangesNow() const;
  QString filamentChangePlace(int row) const;
  QString filamentChangeText(int row) const;
  QString filamentReferenceName(const SelectionItem& item) const;
  void editFilamentChange(int row, const SelectionItem& here = SelectionItem());
  bool setFilamentChanges(const QJsonArray& events, FilamentChangeDialog* dialog);
  void filamentChangeAt(const SelectionItem& item);
  void filamentChangePicks(bool wanted);
  void followFilamentChangePicks();
  // Filament Change's words for an event at `reference` (measured from
  // `body` when it names one): its name and the height it gives ("Plane1:
  // 15 mm above the bed"), and why it would be left out (empty: none).
  std::pair<QString, QString> filamentTrialPlace(const QJsonValue& reference, const QJsonValue& body,
                                                 bool pause) const;
  void filamentChangesChanged(const QStringList& bodies, bool shown, const QString& plate = QString());
  void showFilamentChangePreview();
  void endFilamentChanges();
  void filamentChangeHere(const SelectionItem& item);
  // The faces the schedule's events are at, in an input's colour, for Send
  // to Slicer's marks.
  std::vector<std::pair<SelectionItem, QColor>> filamentChangeMarks() const;
  void addPendingFilamentChange();
  mutable QJsonObject m_filamentChanges;
  mutable bool m_filamentChangesStale = true;
  mutable QString m_filamentChangesLogged;
  QPointer<FilamentChangeDialog> m_filamentChangeDialog;
  bool m_filamentChangePicking = false;
  SelectionItem m_filamentChangeHere;
  QStringList m_filamentPreviewBodies;
  bool m_filamentPreviewShown = false;
  // The schedule the section edits: a print plate's id (Plates…), empty
  // for the design's (Send to Slicer); the plate Filament Change Here…
  // opens Plates… on, and the plate a face's body prints on.
  QString m_filamentPlate;
  QString m_filamentChangeHerePlate;
  QString printPlateOf(const SelectionItem& item) const;
  // Whether a face is its body's print bed face (mitcad#731): one of the
  // faces the stored name finds (`bedFaces`, the body's names at the
  // marker), by name or by the faces of the shape
  // (MainWindowContextMenu.cpp).
  static bool isPrintBedFace(const SelectionItem& face, const QStringList& bedFaces,
                             const std::shared_ptr<geometry::Shape>& shape);
  // Import from Slicer… of 3D Print (mitcad#655): a slicer's file into the
  // design, its line and report kept in `target`.
  void importPrintSettings(const std::shared_ptr<PrintImport>& target);
  // The design's printer as 3D Print shows it (mitcad#640): the root's
  // effective printer profile, or that there is none.
  QString designPrinterName() const;
  // The dialect of a 3MF's print settings without a slicer of a known one
  // (mitcad#655): the slicer the design's printer came from, else Bambu
  // Studio.
  QString designDialect() const;
  // 3D Print's New printer… / New process… (mitcad#655): a new profile of
  // `kind` in this design, made its choice in one undo step (`current`, the
  // choice now, is not used: Save to puts it into a library). Its row key;
  // empty when it was refused.
  QString newDesignProfile(const QString& kind, const QString& current);
  // 3D Print's Own settings (mitcad#655): the owners below the root with
  // process values of their own, {uid, name, "Body1: Walls"}, each once.
  QVector<QStringList> processOwnSettings() const;
  // The appearance colours the view shows of bodies (all when empty), as
  // `export`'s `colors` for 3MF files.
  QJsonObject appearanceColors(const QStringList& bodies) const;
  // What Save As Mesh writes for the items (mitcad#734,
  // files/MainWindowSaveAsMesh.cpp).
  MeshPlan saveAsMeshPlan(const Selection& items) const;
  // The name File › Export proposes for the items, without the extension,
  // by Save As Mesh's rule (mitcad#1164): one body's, one component's, else
  // the design's.
  QString exportName(const Selection& items) const;
  // The bodies File › Export's "Selected bodies" writes for the items
  // (mitcad#2298, files/MainWindowSaveAsMesh.cpp): bodies, the bodies of
  // faces, edges and vertices, and a component's bodies where its
  // occurrence places them (the root's: every body).
  QStringList exportBodies(const Selection& items) const;
  // The placements of those bodies "Selected bodies" writes (mitcad#4107,
  // files/MainWindowSaveAsMesh.cpp): `export`'s `occurrences`, the
  // occurrences the items were picked in (meshItemsOccurrences).
  QJsonObject selectionExportOccurrences(const Selection& items) const;
  // What such an export says of the wings it leaves out as their structures'
  // references (mitcad#7196, meshItemsReferences).
  QStringList selectionLeftOut(const Selection& items) const;
  // The bodies and faces the context menu's Appearance… gives the
  // Appearance tool (mitcad#1059): those the selection stands for (bodies,
  // faces, and the bodies of edges and vertices), each once.
  Selection appearanceTargets() const;
  void closeDocument();
  void addRecentFile(const QString& path);
  void updateRecentMenu();
  // Offers to save unsaved changes, those of a title block being edited
  // first (mayDropTitleBlock); false when the user cancels.
  bool maybeSave();
  // maybeSave before an open replaces the design: a model error out of its
  // Save is said in the message band and stops the open (mitcad#4335).
  bool maybeSaveBeforeOpen();
  bool isModified() const;
  // Modified by an edit, not only by the names its opening took from the
  // linked designs (mitcad#7823): what edit locks, syncs and newer versions
  // of the file keep safe. Reading the file again takes those names again.
  bool hasOwnChanges() const;
  QString documentName() const;
  // Where a file dialog starts: the design's folder, else the project,
  // the Projects panel's folder, else Documents.
  QString fileDialogDirectory() const;
  // Where a file dialog of the group starts: its last folder while it
  // exists, else fileDialogDirectory() (mitcad#498, framework/DialogFolders).
  QString dialogFolder(DialogGroup group) const;
  // Follow the initial folder (mitcad#7912, files/MainWindowInitialFolder.cpp,
  // app/command-notes/initial-folder.md): the folder the design was first
  // saved in while the preference is on and there is one, else empty.
  QString followedFolder(DialogGroup group) const;
  // Where Save As starts on this computer: that folder, else
  // dialogFolder(DialogGroup::Open).
  QString saveAsStartFolder() const;
  // After a save wrote the design's file at `path`, which was at `previous`
  // before it ("" for a first save): the first folder kept, or taken along.
  void keepInitialFolder(const QString& previous, const QString& path) const;
  // A new, empty document (New, Close, a file brought in as a document).
  // False when replacing the current design is cancelled or refused.
  bool installEmptyDocument(const QString& name, QString* error = nullptr,
                            const QString& preset = QStringLiteral("hybrid"));
  // Logs `Opened the new design with <name> active` (mitcad#844, mitcad#898).
  void logNewDesignActive();
  // Preferences changed the default units for new designs: the untitled
  // designs nothing is made in yet take them (mitcad#1452).
  // The same for Default material (mitcad#6570).
  void newDesignUnitsChanged();
  // The name and the file of a new design (mitcad#8218,
  // files/MainWindowNewDesign.cpp). beginNewDesign: the window's design is a
  // new, empty one, named by Preferences' pattern, and its file is due;
  // nameNewDesign names it (again: shown from the Start page, or the pattern
  // changed while nothing is made in it).
  void beginNewDesign();
  void nameNewDesign();
  void newDesignNameChanged(const QString& pattern);
  // The user has begun to work in a design that has no file and no name of
  // its own, and no command, job or import holds it.
  bool newDesignHasWork() const;
  // Save new designs at once in: the design's file made in the preference's
  // folder, as Save writes it, at New Design, and at the first change of the
  // one MitCad starts with or keeps under the Start page. Once for each
  // design; not for one whose first save offers a project.
  void saveNewDesignAtOnce();
  void saveNewDesignAtFirstChange();
  void resetCommandState();
  void updateWindowTitle();

  // A profile's face as last shown, kept while the model's hash of its
  // region and its occurrence's placement stay the same (showProfiles).
  struct ProfileFace {
    QString hash;
    gp_Trsf placement;
    TopoDS_Shape face;
    TopoDS_Shape unplaced; // the same face before the placement
  };

  // Model and workflow state belong to the presentation-independent
  // document session. These references adapt the existing Qt host.
  DocumentSession* m_documentSession = nullptr;
  QString m_mcpDocumentId;
  QString m_mcpCaller; // the MCP connection whose call runs now (setMcpCaller, mitcad#3224)
  QString m_mcpNavigator; // the MCP connection whose ui_navigate gave the axes last (mitcad#3226)
  bool m_mcpRequestActive = false;
  int m_mcpAgents = 0;                     // connected MCP clients (mitcad#265)
  QStringList m_mcpAgentNames;             // client-supplied display labels, not identities
  mcp::AgentIndicator* m_agentIndicator = nullptr; // beside the project indicator (mitcad#710)
  AccountIndicator* m_accountIndicator = nullptr;   // beside the project indicator (mitcad#2628)
  std::function<void(const QStringList& ids)> m_mcpDisconnect; // ends these agents' connections
  bool m_mcpSketchEdited = false;          // an agent changed the sketch being edited
  rust::Box<Document>& m_document = m_documentSession->state().document;
  ModelWorker* m_worker = &m_documentSession->worker();
  bool m_closePending = false; // the window closes when the job is back
  QHash<QString, ProfileFace> m_profileFaces; // by "<sketch>|<region>"
  // Those of a dense sketch hidden since, for its next edit (mitcad#6402):
  // the view shows a region again as it was drawn while its face is the same.
  QHash<QString, ProfileFace> m_profileFacesAside;
  // The faces itemShape gave for selected profiles, unplaced, kept while
  // the regions stay the same (mitcad#2719, mitcad#6402). Like
  // m_profileFaces, whose faces it takes where the view shows the profile,
  // built from the region's numbers and read on the UI thread (itemShape
  // cannot run while a job computes the model).
  mutable ItemProfileFaces m_itemProfileFaces;
  QJsonArray m_currentProfiles; // exact region keys, including hidden profiles
  bool m_actionRefreshPending = false;
  // Answers of queries while the actions are updated (updateActions).
  QHash<QString, QJsonValue>* m_queryMemo = nullptr;
  // While shareReads' answers are in use, by the query's text: how often each
  // was asked, and how long its one read took. For its line in the log.
  struct ReadCount {
    QHash<QString, int> asked;
    QHash<QString, qint64> nanoseconds;
  };
  ReadCount* m_readCount = nullptr;
  // What the snapshot of the running refresh read (DocumentSnapshot::answers,
  // mitcad#7018) and the model's state then: the view's bodies and the
  // commands' availability take them instead of asking the model again,
  // while nothing may have changed it. None outside a refresh.
  struct RefreshAnswers {
    std::optional<CommandContext::ModelState> state;
    QHash<QString, QJsonValue> byName;
  };
  std::optional<RefreshAnswers> m_refreshAnswers;
  // While the commands' availability is worked out (updateActions): says so
  // in the log of a `joints` query (mitcad#6427).
  bool m_updatingAvailability = false;
  QString& m_filePath = m_documentSession->state().filePath;
  QString& m_documentName = m_documentSession->state().documentName;
  DocumentSession::State::ProposedName& m_proposed = m_documentSession->state().proposed; // mitcad#8218
  bool m_newDesignFileDue = false;    // a new design whose file was not tried yet (saveNewDesignAtOnce)
  bool m_newDesignFileQueued = false; // its first change is seen, its file follows
  bool m_startActionNewDesign = false; // the Start action makes a new design: no file before its first change
  AutosaveManager* m_autosave = nullptr; // writes to the recovery folder (P8)
  // A recovered document's file as the earlier session had it (fileDigest;
  // P8c): Save asks before writing over a change made since. Cleared by
  // Save and by a new document.
  std::optional<QString>& m_recoveredDigest = m_documentSession->state().recoveredDigest;
  DesignFileWatch* m_fileWatch = nullptr; // the design's own file (mitcad#5170)
  bool m_fileWatchPending = false;
  // Versions (P12d): the file's blob ids as opened or last saved, in the
  // folder and in the latest version (null: none), so that Save notices a
  // change made outside Mitcad; cleared by a new document.
  using VersionBase = DocumentSession::State::VersionBase;
  std::optional<VersionBase>& m_versionBase = m_documentSession->state().versionBase;
  // The path the file had in the history when it was renamed outside
  // Mitcad (absolute), recorded with the next version.
  QString& m_renamedFrom = m_documentSession->state().renamedFrom;
  // A project's folder for an untitled design (New Design): where Save As
  // puts it.
  QString& m_projectDir = m_documentSession->state().projectDir;
  QString m_loggedVersionStatus;
  // The current project (mitcad#89) and its indicator.
  ProjectState m_project;
  ProjectIndicator* m_indicator = nullptr;
  // The Projects panel (mitcad#145) and its dock or card.
  ProjectsPanel* m_projectsPanel = nullptr;
  QWidget* m_projectsContainer = nullptr;
  // How the panel was before a name was typed in it (mitcad#1268).
  struct ProjectsNamingState {
    bool active = false;
    bool hidden = false;
    bool collapsed = false;
  };
  ProjectsNamingState m_projectsNaming;
  // The Configuration panel's card or dock (mitcad#1020).
  QWidget* m_configurationContainer = nullptr;
  // Open Read-Only is opening a design: the lock controller takes no edit
  // lock on it, and the window is read-only.
  bool m_openingReadOnly = false;
  // A new design is opening (mitcad#844, mitcad#898): New Design in a
  // project opening the design it made, or an empty design (New, Close, an
  // empty project, the open design deleted). It opens with the component
  // it stores as active (Component1), as a design read from a file opens
  // with the component it was saved with active (mitcad#1678).
  bool m_openingNewDesign = false;
  // An import is opening (startImportedDocument, startF3dImport): it opens
  // with its root active (mitcad#426), not with the component the import
  // left active.
  bool m_openingImport = false;
  // The open design's edit lock and the read-only mode (mitcad#89).
  LockController* m_locks = nullptr;
  // What the user does in the window, and the design's times (mitcad#6378).
  DesignActivity* m_activity = nullptr;
  WorkTime m_workTime;
  // MitCad Cloud projects (mitcad#1957, cloud/MainWindowCloud.cpp).
  CloudController* m_cloud = nullptr;
  // Save as New Version writes a read-only window's file all the same, and
  // the editing that ends when the window turns read-only finishes.
  bool m_writeAnyway = false;
  // The lock changed while a job computed the model: the window follows it
  // once the job ends (mitcad#888).
  bool m_readOnlyChangePending = false;
  // The next document installed keeps the camera (a read-only window
  // following the editor's versions, Revert).
  bool m_keepView = false;
  // The next document installed leaves a shown Start page shown (the
  // untitled design restarted in new default units, mitcad#1452).
  bool m_keepStartPage = false;
  // The Start action waits to run (mitcad#3546): the page shown at launch,
  // runStartActionAtLaunch not yet called; and whether the recovery
  // question at the start found work to offer, which comes first.
  bool m_startActionPending = false;
  bool m_recoveryOfferedAtStart = false;
  // No design open: on the Start page at launch or after closing the last
  // design (closeToStartPage, mitcad#2142).
  bool m_noDesign = false;
  // The window's design was made with New Design (mitcad#6295), not by
  // MitCad at launch or after the last design closed: it is kept, however
  // empty, when another design is opened (WindowManager::reusable). Cleared
  // with each design installed.
  bool m_madeWithNewDesign = false;
  // The Start page's project and folder (relative) when the window's
  // untitled design was begun from the page (noteNewWorkPlace,
  // mitcad#5750): offered at its first save; cleared with each design
  // installed.
  std::pair<QString, QString> m_newWorkPlace;
  // The remote of the current project: sync, sending versions, its state
  // in the indicator (P12 remote).
  RemoteController* m_remote = nullptr;
  // Live updates through an MQTT broker (mitcad#89).
  LiveController* m_live = nullptr;
  bool& m_changeNoted = m_documentSession->state().changeNoted;
  QMenu* m_recentMenu = nullptr;
  QList<QPair<int, QPointer<QAction>>> m_panelEntries; // addPanelEntry, by rank
  QPointer<F3dImport> m_import; // an .f3d import in progress
  // The deviating results of the .f3d design imported last (mitcad#379):
  // the items the user left as the file's stored geometry, and the first
  // item kept parametric in the run since (the items after it were
  // replayed on its result and are asked again; -1: none).
  QString m_deviationsPath;
  QHash<qint64, bool> m_deviationsDeclined;
  qint64 m_deviationsRerunFrom = -1;
  // The file the open design was imported from (mitcad#4670): Send
  // Feedback offers it. Set once an import opened as the document is
  // installed, kept through its saves in this window, cleared when another
  // design is installed.
  QString m_importedFrom;
  // The same file as Send Feedback takes it: whether that import had
  // errors, and the other files it read (an assembly's, mitcad#7096).
  report::ImportedFile m_importedFiles;
  OcctViewer* m_viewer = nullptr;
  CommandRegistry* m_registry = nullptr;
  Ribbon* m_ribbon = nullptr;
  // Floating chrome on macOS: the title bar and ribbon above the view; placed by createPanels().
  QWidget* m_header = nullptr;
  // The top bar of Windows and Linux (floatingTopCards(), mitcad#425, mitcad#429, mitcad#1990), in
  // both layouts (mitcad#2082): in the Floating layout the title bar row over the view without a card,
  // it and the toolbar panel rows of createFloatingPanels(); in the Docked layout at the window's top
  // with the panel under it (createDockedTopBar).
  TitleBar* m_titleRow = nullptr;
  // The Docked top bar (createDockedTopBar): the toolbar panel's holder under the title row, hidden
  // over the Start page as the Floating layout hides the panel; the parts as last logged.
  QWidget* m_dockedPanel = nullptr;
  QString m_loggedDockedTopBar;
  CommandSearch* m_search = nullptr;
  // Recent Commands' own window (R, mitcad#3849).
  CommandSearch* m_recentSearch = nullptr;
  ViewController* m_viewController = nullptr;
  SpaceMouseController* m_spaceMouse = nullptr; // 3D mice (mitcad#951)
  UpdateController* m_updates = nullptr; // automatic updates (mitcad#9), the application's (mitcad#1890)
  ReportCenter* m_reports = nullptr;     // feedback and error reports (mitcad#61, mitcad#62)
  sketch::SketchController* m_sketch = nullptr;
  // The Symbol Library's cards and search (mitcad#6225), made when first
  // used, and what the open cards are for.
  symbols::SymbolBrowser* m_symbolBrowser = nullptr;
  symbols::SymbolSearch* m_symbolSearch = nullptr;
  symbols::SymbolExportCard* m_symbolExport = nullptr;
  QString m_symbolBrowserFor;
  QString m_symbolExportFor;
  int m_symbolBasePick = 0; // the running pick of Export as Symbol's base point
  sketch::ShownDimensions* m_shownDimensions = nullptr; // (mitcad#1772)
  // A command's active input picks profiles (its filter has
  // SelectKind::Profile, set by inputActivated): the Show Dimensions labels
  // are not drawn over them meanwhile; the rows' setting is not changed
  // (GitHub mitcad/Mitcad#1844, mitcad#5900).
  bool m_profilePick = false;
  bool m_spatialLoops = false; // followSpatialLoops()
  sketch::SketchPalette* m_palette = nullptr;
  QStackedWidget* m_timelinePlace = nullptr;   // the timeline or the sketch's items
  sketch::SketchItemList* m_sketchItems = nullptr; // (mitcad#1492)
  // The palette's page of the command pages: the palette, or in the docked
  // layout a scroll area around it (mitcad#412).
  QWidget* m_palettePage = nullptr;
  // 3D sketches (mitcad#1524): the controller, the 3D Sketch Palette and
  // its page, Create Sketch's kind row on the idle page and the kind
  // chosen for the sketch it makes.
  sketch::Sketch3dController* m_sketch3d = nullptr;
  sketch::Sketch3dPalette* m_palette3d = nullptr;
  ViewPanes* m_viewPanes = nullptr; // null in the AppKit frontend (mitcad#7663)
  QWidget* m_palette3dPage = nullptr;
  QWidget* m_sketchKindRow = nullptr;
  QToolButton* m_sketchKind2d = nullptr;
  QToolButton* m_sketchKind3d = nullptr;
  bool m_sketchSpatial = false;
  // Whether showSketchKindRow was last told that a plane is waited for: the
  // row itself stays hidden while a curve of the 3D Curves menus waits.
  bool m_planePickShown = false;
  // The 3D Curves menus' command (mitcad#7918) that waits for its plane,
  // and the one whose sketch is open.
  QString m_sketchCurve;
  QString m_openSketchCurve;
  // The sketch tool shown checked (mitcad#1027): the command whose run is
  // starting one, and the one checked.
  QString m_startingSketchTool;
  QString m_checkedSketchTool;

  QAction* m_confirmAction = nullptr;
  QAction* m_cancelAction = nullptr;
  QMetaObject::Connection m_focusRepeat; // focus changes update Enter's state (mitcad#1620)
  RepeatKeyFilter* m_repeatKeys = nullptr; // the command Repeat's own key (mitcad#2052)
  QHash<int, QAction*> m_filterActions; // SELECT group, by SelectFilter
  // Their quick choices (mitcad#3857, MainWindowSelection.cpp): the rows'
  // keys in the menu's order, Unrestricted and the Only submenu's rows.
  QList<int> m_filterOrder;
  QAction* m_filterUnrestricted = nullptr;
  QHash<int, QAction*> m_filterOnlyActions;

  BrowserController* m_controller = nullptr;
  // The document's structure as last read (refreshScene).
  DocumentSnapshot m_snapshot;
  // Occurrence paths ("O1/O4") and where they place their components.
  QHash<QString, gp_Trsf> m_placements;
  Selection& m_isolation = m_documentSession->state().isolation;
  bool& m_originShown = m_documentSession->state().originShown;
  QJsonValue& m_section = m_documentSession->state().section;
  SectionWorker* m_sectionWorker = nullptr; // mitcad#438
  mutable SectionState m_sectionState;
  SectionReport m_sectionReport; // mitcad#1230
  QString m_loggedCaps;       // the section caps last logged
  QString m_loggedReach;      // how far the bodies reach in front of the sketch, last logged
  // The placed shapes' boxes it was measured with (mitcad#1646).
  QHash<QByteArray, Bnd_Box> m_reachBoxes;
  QString m_loggedThreads = QStringLiteral("Cosmetic threads shown: 0"); // as last logged
  // The design's own threads as shown, how many, and the linked bodies
  // shown with their rings (showThreads, mitcad#6716).
  std::vector<PlacedThreadRings> m_ownThreads;
  int m_ownThreadCount = 0;
  LinkedThreadRings m_linkedThreads;
  std::vector<LinkedThreadRings::Body> m_linkedBodies;
  bool m_linkedThreadsAsked = false;  // a read waits or runs
  int m_linkedThreadsAnswered = 0;    // reads that ended, for the log
  QString m_loggedLinkedThreads;
  QString m_loggedThreadRings; // each thread's first and last ring, as last logged (mitcad#5546)
  QString m_loggedFlatForms = QStringLiteral("Flat pattern forms shown: 0"); // as last logged (mitcad#3265)
  QString& m_lastError = m_documentSession->state().lastError;
  QString& m_lastModelError = m_documentSession->state().lastModelError; // with its tail, for the MCP (mitcad#1897)
  QString& m_lastErrorSubject = m_documentSession->state().lastErrorSubject; // mitcad#3715
  bool& m_lastCancelled = m_documentSession->state().lastCancelled;
  int m_refusedCommand = -1; // of the last runModelCommandSteps (mitcad#7004)
  // A dialog's preview runs (mitcad#3715, runPreviewCommand): a refusal is
  // the dialog's to show, and a success puts no refusal right.
  bool m_previewCommand = false;
  // The subjects of the commands that succeeded in a step of several
  // (runModelCommandSteps), put right when the whole step succeeded; null
  // outside one.
  QStringList* m_heldResolves = nullptr;
  QString m_placementNote; // the last command's placement warning (mitcad#292)
  // A warning the running application panel's OK leaves for the band, shown
  // after its "Done." when the panel has closed (mitcad#2837: a setup kept
  // that cannot be machined yet); Cancel drops it.
  QString m_commandEndWarning;
  QString m_shownParentsNote; // the last hidden parents a command showed (mitcad#1995)
  QString m_remarkNote;       // the command's feature remarks, said when it closes (mitcad#2810)
  QStackedWidget* m_commandPages = nullptr;
  QPointer<QWidget> m_panelScroll; // the running command's panel page
  // A command set aside while a sketch it uses is edited (mitcad#1648,
  // editSketchInCommand): the session and its panel page, its input that
  // names the sketch, the sketch, and the features made before its feature.
  // Leaving the sketch brings it back (resumeSketchingCommand).
  QPointer<CommandSession> m_sketchingSession;
  QPointer<QWidget> m_sketchingPage;
  QString m_sketchingInput;
  QString m_sketchingSketch;
  int m_sketchingAdded = 0;
  void resumeSketchingCommand();
  // A read-only inspection over a modeling command (mitcad#2769, GitHub
  // mitcad/Mitcad#823; CommandDef::opensOverCommands, Measure;
  // MainWindowOverCommand.cpp): the command set aside with its panel page
  // while the inspection's panel is open; its end brings them back
  // (returnToOverCommand). overCommandRefusal: why the inspection cannot
  // open over the running command now (empty: it can; also empty for a def
  // that does not open over commands at all).
  QPointer<CommandSession> m_overSession;
  QPointer<QWidget> m_overPage;
  bool opensOverCommand(const CommandDef& def) const;
  QString overCommandRefusal(const CommandDef& def) const;
  void openOverCommand(const CommandDef& def);
  void returnToOverCommand(const QString& closed);
  // Cancels the inspection over a command and then the command (closing
  // the window, read-only): nothing stays set aside.
  void cancelCommands();
  QLabel* m_idleInfo = nullptr;
  QHash<QString, QString> m_idleMeasurements;
  // The card's reads off the UI thread (mitcad#4944), their answers kept
  // in m_idleMeasurements; the batch's job while it runs (to stop one of an
  // older selection), a batch's start queued, and the busy mark at the
  // card's top right corner while a line waits (docs/ui-conventions.md
  // "Busy without moving").
  SelectionCardReads m_cardReads{m_idleMeasurements};
  // updateIdleHighlights' and updateIdleCard's passes over the selection
  // (mitcad#7748).
  SelectionPasses m_highlightPasses;
  SelectionPasses m_cardPasses;
  // (Also a read of the linked bodies' threads, which gives way alike,
  // mitcad#6716.)
  ModelJob* m_cardReadsJob = nullptr;
  bool m_cardReadsStarting = false; // while it starts (busyChanged)
  bool m_cardReadsQueued = false;
  BusyMark* m_idleBusy = nullptr;
  // How long the last updateIdleView took for its highlights and its card,
  // in milliseconds (the "Selection timing:" log line, mitcad#981).
  qint64 m_idleHighlightMs = 0;
  qint64 m_idleCardMs = 0;
  // Of the card's time: its model reads on the UI thread (none since they
  // run on the model's worker, mitcad#4944).
  qint64 m_idleMeasureMs = 0;
  QWidget* m_idlePage = nullptr;
  AutoselectPanel* m_autoselect = nullptr;
  QStringList m_timelineSelection;
  QStringList m_timelineHover;
  QString m_loggedTimelineHover;
  // The notice places painted (mitcad#1327, hoverNoticePlaces): where the
  // notice is shown, its places, a command preview's bodies to find them
  // in, the line last logged; the feature the status line's message is
  // about (its places when the pointer is over it).
  QString m_noticeHoverSource;
  QJsonArray m_noticeHover;
  std::vector<BodyDisplay> m_noticeHoverBodies;
  // What showUsedGeometry draws, the selection there was then, which it is
  // drawn without, and the points frameShownGeometry frames (mitcad#7005).
  std::vector<HighlightDisplay> m_usedGeometry;
  Selection m_usedGeometrySelection;
  std::vector<gp_Pnt> m_framedCorners;
  QString m_loggedNoticeHover = QStringLiteral("none");
  // Hovered while a job computed the model: drawn when it ends (mitcad#1600).
  bool m_noticeHoverWaits = false;
  QString m_statusFeature;
  // The pointer over the status line, and the feature whose places it
  // gave last (mitcad#1609: a message shown in place of the hovered one
  // gives its own).
  bool m_statusHovered = false;
  NoticeHover m_statusNoticeHover;
  // The pointer over the Docked status line or the message band's text:
  // the places of the feature its message is about.
  void installNoticeHover();
  // The context menu of the Docked status line's message (mitcad#7827,
  // MainWindowMessageMenu.cpp).
  void installStatusMessageMenu();
  void showStatusMessageMenu(const QPoint& global);
  void updateStatusNoticeHover();
  // Sketch curves in the Browser (mitcad#1978; MainWindowBrowserCurves.cpp):
  // the sketches' curve rows while the command's active input takes sketch
  // curves (`filter`, its kinds now), none otherwise; the pointer over a
  // row paints the curve. Each sketch's rows read once per document state.
  void installBrowserCurves();
  void updateBrowserSketchCurves(SelectFilter filter);
  void previewBrowserCurve(const BrowserNode& node);
  QHash<QString, QVector<BrowserSketchCurve>> m_browserCurveCache;
  bool m_browserCurvesWait = false;
  Selection m_autoselectPreview; // hover only; never part of the actual selection
  SelectionCreatePanel* m_selectionCreate = nullptr; // the card's Create row (mitcad#619)
  QString m_loggedSelectionCreate = QStringLiteral("none"); // its log line last logged (UI tests)
  SelectionCreatePanel* m_selectionComponent = nullptr; // the card's Component row (mitcad#4355)
  QString m_loggedSelectionComponent = QStringLiteral("none"); // its log line last logged (UI tests)
  Selection m_selectionCardPlacesOf; // the selection the rows' button places were last logged for (UI tests)
  int m_selectionCardPlacesDue = 0; // how many timers are still to log all the rows' button places (UI tests)
  QHash<QString, QPoint> m_loggedSelectionCardButtons; // "component Copy": its place last logged (UI tests)
  QString m_loggedCardLevel; // the selection card's level last logged (mitcad#1040, UI tests)
  MakeBodyCard* m_makeCard = nullptr; // the selected body on the Make tab (mitcad#1049)
  QString m_loggedMakeCard = QStringLiteral("none"); // its log line last logged (UI tests)
  QLabel* m_statusLabel = nullptr;
  // The status line message's level and its icon beside it (mitcad#1040).
  NoticeLevel m_statusLevel = NoticeLevel::Hint;
  // The source of the status line's error (mitcad#1621, showSourceError):
  // empty for none; the one the next status message takes; the source of
  // an error raised in this turn of the event loop.
  QString m_statusSource;
  QString m_nextStatusSource;
  QString m_freshSourceError;
  // What the status line's error is about (mitcad#2181,
  // MessageEntry::subject: `parameter/<name>`, `feature/<uid>`; empty for
  // none), and the subject of the parameter command that runs, which its
  // refusal takes (runParameterCommand).
  QString m_statusSubject;
  QString m_nextStatusSubject;
  // The places the status line's message names itself (mitcad#3273,
  // showPlacedStatus; MessageEntry::places), and those the next status
  // message takes.
  QJsonArray m_statusPlaces;
  QJsonArray m_nextStatusPlaces;
  // The details the next status message takes (mitcad#4397,
  // showDetailedStatus; MessageEntry::details).
  MessageDetails m_nextStatusDetails;
  // The files the next status message takes (mitcad#7827, showFileStatus;
  // MessageEntry::files), and those the refusal of the model command that
  // runs is about (locateMissingFile).
  QStringList m_nextStatusFiles;
  QStringList m_commandFiles;
  // The next status message is a sketch's notice (mitcad#4535,
  // showNotice; MessageCenter::post's `notice`).
  bool m_nextStatusNotice = false;
  // The subject the next status message takes whatever its text
  // (mitcad#5381, showSubjectStatus).
  QString m_nextStatusOwnSubject;
  // What stands before the next status message (mitcad#7409: "Nothing was
  // deleted." before a refusal, whose own text still tells what it is
  // about).
  QString m_nextStatusLead;
  QLabel* m_statusIcon = nullptr;
  // What the status shows is a hint (showHint), not a warning or an error:
  // an open drawing clears it (mitcad#1008, updateDrawingChrome).
  bool m_statusIsHint = true;
  // The window's messages, the Floating message band, the history and the
  // Docked status bar's button that opens it (mitcad#1042).
  MessageCenter* m_messages = nullptr;
  MessageBand* m_messageBand = nullptr;
  MessageHistory* m_messageHistory = nullptr;
  QToolButton* m_messageHistoryButton = nullptr;
  QString m_loggedHistoryButton;
  // The button the next status message posts with (showActionStatus,
  // mitcad#1416): its label and what it does.
  QString m_statusActionLabel;
  QString m_statusActionTooltip; // its button's (mitcad#2090)
  std::function<void()> m_statusActionRun;
  // The Docked status bar's button of the message shown (mitcad#1416),
  // what it does, and its place last logged (logStatusActionPlace).
  QToolButton* m_statusActionButton = nullptr;
  std::function<void()> m_statusButtonRun;
  QString m_loggedStatusAction;
  void logStatusActionPlace();
  // A second button before it (mitcad#3617: the linked-source notice's Edit
  // in Place before Open Linked Design), set with the next action message
  // only (showActionStatus's `lead`), and the Docked status bar's button,
  // what it does and its place last logged.
  MessageButton m_statusLead;
  QToolButton* m_statusLeadButton = nullptr;
  std::function<void()> m_statusLeadRun;
  QString m_loggedStatusLead;
  // Hides the Docked status bar's buttons and forgets what they do.
  void hideStatusActionButtons();
  // Finish Edit in Place in the toolbar (mitcad#3617, files/
  // MainWindowEditInPlace.cpp): the labeled button right before the command
  // search field, shown only while a design is edited in place; it runs
  // assemble.finish_edit_in_place. Logged "Toolbar Finish Edit in Place
  // shown at x,y" and "Toolbar Finish Edit in Place hidden".
  QWidget* createFinishInPlaceButton();
  void updateFinishInPlaceButton();
  void logFinishInPlaceButton();
  QToolButton* m_finishInPlaceButton = nullptr; // owned by the toolbar
  QString m_loggedFinishInPlace;
  // Linked designs (mitcad#1416; files/MainWindowLinks.cpp): a message with
  // a button in the band (and the status line), and the files of the
  // design's linked designs watched for changes.
  // `source`: what raised it (mitcad#2090), which closing takes the
  // message and its button away (closeMessageSource); `tooltip`: the
  // button's.
  void showActionStatus(const QString& message, NoticeLevel level, const QString& action,
                        std::function<void()> run, const QString& source = QString(),
                        const QString& tooltip = QString(), MessageButton lead = MessageButton());
  // An edit refused because the component is linked: the notice with Open
  // Linked Design instead of the bare failure; false for any other error.
  // `lead` stands before the notice (m_nextStatusLead).
  bool showLinkedRefusal(const QString& message, const QString& lead = QString());
  // The notice itself: `component` (its name) is linked from `path`;
  // `owner`, the linked design's uid when the caller knows it (the feature
  // editor's), else the refusal resolved against the snapshot
  // (linkedRefusalOwner). With Edit in Place before Open Linked Design
  // where Edit in Place is available for that owner (mitcad#3617), else
  // Open Linked Design alone. For a component inside a design linked with
  // its components (mitcad#3894): `part`, its name ("<part> is part of
  // <component>, which is linked from <file>"), and `target`, its uid when
  // known, the component Edit in Place makes active in the linked design
  // (empty: the linked design is edited as a whole).
  // `more`: the model's sentence after its refusal (mitcad#4005: Pose
  // Component on a part of a linked design points to Flexible), added to
  // the notice. `lead` stands before it (m_nextStatusLead).
  void showLinkedNotice(const QString& component, const QString& path, const QString& owner = QString(),
                        const QString& part = QString(), const QString& target = QString(),
                        const QString& more = QString(), const QString& lead = QString());
  // `message` with the actions of the design linked from `path`: Edit in
  // Place where it is available for `owner`, and Open Linked Design; `owner`
  // and `target` as showLinkedNotice has them. `refused` names what was
  // refused in the log.
  void showLinkedActions(const QString& message, const QString& path, const QString& owner, const QString& target,
                         const QString& refused);
  // Opens the file a link's path names (relative to this design's folder)
  // in a tab of its own, or brings its tab forward.
  void openLinkedFile(const QString& path);
  // The same, giving the window that shows it (this one with one window
  // only); null when it could not be opened (said in the status bar).
  MainWindow* openLinkedWindow(const QString& path);
  // Edit in Source Drawing of a linked drawing view (mitcad#3661): the
  // linked design opened, its drawing `drawing` on the sheet `sheet` with
  // the view `view` selected.
  void openLinkedDrawingView(const QString& path, const QString& drawing, int sheet, int view);
  // A linked design changed or was saved: the open drawing drawn again
  // (its linked drawing views, mitcad#3661).
  void refreshLinkedDrawing();
  // Insert Drawing View… (mitcad#3661): a linked design, its drawing and a
  // view of it chosen, and placed on the sheet shown.
  void insertDrawingView();
  // Fillable Inspection Fields checked or not on the ribbon (mitcad#6963).
  void showFillableFields(bool on);
  // What reading the linked files again on opening said: a line naming the
  // file for each component that took its changed file, a warning for one
  // that could not. `unread`: the answer's `unread_files`, whose paths go
  // with their lines (mitcad#7827).
  void showLinkMessages(const QJsonArray& messages, const QJsonArray& unread);
  // The lines a model command's answer gives of designs linked with their
  // components and options read again (mitcad#4253, its `link_messages`:
  // Edit Options or a parameter edit dropped a placement's own value),
  // shown as Update Link shows its lines, and logged. `command`: the model
  // command's name.
  void noteLinkMessages(const QString& command, const QJsonObject& result);
  // The linked files that changed since the design took their bodies, once
  // `file` did (empty: whichever did): their rows are marked, and the band
  // says "<file> changed" with Update, of several "2 linked files changed:
  // …" with Update All Links (mitcad#8096). Nothing is updated on its own.
  // Later, when the model is busy.
  void checkLinkedFiles(const QString& file = QString());
  // Another tab saved `path` (WindowManager::designSaved).
  void linkedDesignSaved(const QString& path);
  // The files the watcher watches: those the snapshot's linked designs name.
  bool refreshSnapshot();
  // A held sketch drag's step shown (refreshScene, mitcad#4899): only what
  // the step can change. False when this is no such step, or the last whole
  // refresh did not read the design: the whole refresh is due.
  bool refreshHeldSketchDrag();
  // Whether this refresh is a held drag's step in a sketch of the design or
  // of a drawing's sheet, which keeps the last snapshot (mitcad#6624,
  // mitcad#6875).
  bool keepsSnapshot() const;
  // m_snapshot was read whole by the last refresh (a held sketch drag's
  // steps then keep it, mitcad#6624).
  bool m_snapshotRead = false;
  // Names a query of the model that the log times ("Timing <what>: ...")
  // for as long as it is asked.
  void timeQuery(const QJsonObject& request, std::optional<ScopedTiming>& timing) const;
  // The regions the commands' availability asked for last (updateActions),
  // which stand while the button is held on a sketch's geometry; undefined:
  // not asked since the snapshot was read.
  QJsonValue m_availabilityProfiles = QJsonValue(QJsonValue::Undefined);
  // The refresh after a roll of the timeline or an edit, read in the
  // command's job (mitcad#5714, mitcad#6624; MainWindowRollReads.cpp,
  // framework/RollReads.hpp): what the job read, with the shapes of the
  // shown sketches' entities, made from those the window shows (`before`),
  // and what the refresh took.
  struct RollRefresh {
    QString command; // the model command's name
    RollReads reads;
    QHash<QString, SketchShapeCache> before;
    QHash<QString, SketchShapeCache> shapes;
    bool snapshotTaken = false;
    int sketchesTaken = 0;
    qulonglong entitiesTaken = 0;
    int facesTaken = 0;
  };
  DocumentSession::RefreshReads rollReads(const QString& command); // asked before the job
  // Around refreshScene: takes them while they are current, and logs what
  // of them the refresh used.
  void beginRollRefresh();
  void endRollRefresh();
  // Within it: the sketches' answers for the refresh's reads
  // (m_sketchQueries), a sketch's entities into its cache, and a region's
  // flat face with this hash of the model's (null: not made).
  void takeRollSketchAnswers();
  void takeRollSketchShapes(const QString& sketch, SketchShapeCache& cache);
  TopoDS_Shape takeRollFace(const QString& key, const QString& hash);
  std::shared_ptr<RollRefresh> m_rollRefresh; // the last roll's, not taken yet
  std::shared_ptr<RollRefresh> m_refreshFrom; // the running refresh's
  void refreshLinkWatch();
  LinkWatcher* m_linkWatcher = nullptr;
  // Linked designs whose file is not there (mitcad#7826;
  // files/MainWindowMissingLinks.cpp). markMissingLinks puts the expected
  // files into the snapshot just read (true: another one than before);
  // followMissingLinks looks again and shows it, later when the model is
  // busy.
  bool markMissingLinks();
  void followMissingLinks();
  // Linked designs that are out of date (mitcad#8096): markChangedLinks puts
  // the changed files into the snapshot just read (true: others than
  // before), the files read again with `readFiles` or when the links are
  // others; followChangedLinks reads them and shows it, later when the model
  // is busy. changedLinks: those the user can read.
  bool markChangedLinks(bool readFiles);
  void followChangedLinks();
  QVector<ChangedLink> changedLinks() const;
  LinkStates m_linkStates; // as last asked
  QString m_loggedMissingLinks; // as last logged
  void locateMissingLink(const QString& component);
  // Why the link of `component` cannot name `file`; empty: it can.
  QString linkFileRefusal(const QString& component, const QString& file);
  // The components' links given their files (uid, file) in one undo step.
  bool setLinkFiles(const QVector<QPair<QString, QString>>& files, const QString& logName);
  // The links of the project's other designs to files that moved (from,
  // to): the designs that have some, or why they cannot be repaired now;
  // and the repair, recorded as one version.
  QStringList projectDesignsLinking(const QVector<QPair<QString, QString>>& files, QString* refused);
  QJsonObject repairLinksCommand(const QVector<QPair<QString, QString>>& files) const;
  void repairProjectLinks(const QVector<QPair<QString, QString>>& files, const QString& title);
  // Every window with a design of its own.
  QList<MainWindow*> documentWindows() const;
  // Edit in Place (mitcad#2321; files/MainWindowEditInPlace.cpp). While the
  // mode lasts the window's document is the linked design's and the
  // holder's waits here; the tab the design came from has a stand-in
  // meanwhile, which it neither computes nor shows.
  std::optional<rust::Box<Document>> m_inPlaceHolder;
  QString m_inPlaceComponent; // the holder's linked component (uid)
  QString m_inPlaceName;      // its name
  QString m_inPlaceFile;      // the linked design's file
  // The occurrence that shows the assembly around it (`O3`), drawn faded
  // (mitcad#2353).
  QString m_inPlaceOccurrence;
  // The holder's components' Individual Opacity (mitcad#8085), by uid: the
  // view has the linked design's meanwhile.
  QHash<QString, int> m_inPlaceOpacities;
  QPointer<MainWindow> m_inPlaceTab;
  // A lock handover can leave edits pending without updating the holder.
  std::optional<rust::Box<Document>> m_inPlaceKept;
  QString m_inPlaceKeptFile;
  struct SourceSaveBase {
    QString canonicalPath;
    QString digest;
    QString version;
  };
  SourceSaveBase m_inPlaceBase;
  SourceSaveBase m_inPlaceKeptBase;
  AutosaveManager* m_sourceAutosave = nullptr;
  bool m_savingSource = false;
  bool m_openedAsLinkedSource = false;
  // Opening the design took linked files that changed since it was saved
  // (mitcad#8096): it is not modified, as opening it again takes them again,
  // but its file is behind until it is saved, so Save is on.
  bool m_openingTookLinks = false;
  // This tab's design is edited in place in that window, which holds its
  // document until Finish.
  QPointer<MainWindow> m_inPlaceBorrower;
  void registerEditInPlaceCommands();
  // Open Linked Design as a command (mitcad#6574;
  // files/MainWindowLinks.cpp), on the selection as the view's context menu
  // decides it (selectedComponent, linkedDesignToOpen); with no linked
  // design selected it says so in the status line.
  void registerLinkedDesignCommands();
  void openSelectedLinkedDesign();
  // The file of the design that owns `component`, a component inside the
  // linked design at `link` (mitcad#7205): that design's own, or, where it
  // links the component in turn, the file it is linked from, through as many
  // designs as it takes. Their files are read, as a job. `open`: to open it,
  // else to edit it in place. Empty when it was refused, which is said, or
  // canceled.
  QString owningDesignFile(const QString& component, const QString& link, bool open);
  // The file of the design the window's document is: the linked design's
  // while it is edited in place, else the window's own. Its links are
  // followed from this file's folder.
  QString editedDesignFile() const { return m_inPlaceHolder ? m_inPlaceFile : m_filePath; }
  // Edit in Place asked for while another design is edited in place
  // (mitcad#8060): asks, then saves and finishes that one and starts on
  // `component` (of the design edited now) from the holder.
  void editNextInPlace(const QString& component);
  // The holder's component whose design is `file`, inside the design of its
  // component `edited`, `name` preferred; empty when it has none.
  QString holderComponentFor(const QString& edited, const QString& name, const QString& file);
  bool saveInPlaceDesign(bool withDescription = false);
  bool finishInPlace(bool discard, bool keepPending = false);
  // The edit lock of `file` that this window took for Edit in Place without
  // a tab, a Git project's or MitCad Cloud's; nothing when it took none.
  void releaseInPlaceLock(const QString& file);
  std::optional<SourceSaveBase> sourceSaveBase(const QString& file);
  static bool restoreSourceFile(const QString& path, const QByteArray& previous, const QString& writtenDigest);
  bool writeInPlaceDesign(Document& document, const QString& file, const SourceSaveBase& base,
                          const QPointer<MainWindow>& tab, bool withDescription = false);
  // Queues what writeInPlaceDesign wrote to a design of a MitCad Cloud
  // project for upload, as writeFile does (mitcad#6898): in this window's
  // project or another. `over`: the SHA-256 of the file as it was compared
  // last before the write.
  void queueInPlaceUpload(const QString& file, const QString& over);
  // Queues a design file that this window wrote, not its own design's
  // (Edit in Place's save, New Component in its own file, Save Component as
  // Design, Save as Single Body), for upload when it is in a MitCad Cloud
  // project, this window's or another. `over`: as above. Returns what the
  // user was told when it could not be queued ("" otherwise).
  QString uploadWrittenDesign(const QString& file, const QString& over);
  // The SHA-256 of what `file`, about to be written over, holds in a MitCad
  // Cloud project: uploadWrittenDesign's `over`. "" for a new file, one
  // outside such a project, and with MitCad Cloud off.
  QString cloudContentBefore(const QString& file) const;
  // What went wrong with the source save writeInPlaceDesign made last, the
  // file written all the same ("" nothing): said again once the mode has
  // ended, whose own line would hide it.
  QString m_sourceSaveProblem;
  void showSourceSaveProblem();
  bool saveInPlaceEdits();
  bool settleInPlaceEdits();
  // The kept edits dropped, said in the message band.
  void dropKeptInPlaceEdits();
  // Before `path` opens in a window (openFile, Open Project; mitcad#2527):
  // refused while a window edits it in place without a tab (`error` says
  // why), and a window's kept in-place edits of it asked about first (Save,
  // Don't Save, Cancel), so that no older copy is written over the tab's
  // saves later; false when it does not open (`error` empty: canceled).
  bool settleInPlaceForOpen(const QString& path, QString& error);
  bool settleKeptForOpen(QString& error);
  // A command's frozen picks of the assembly (`in_place_notices`) in the
  // message band, after the command.
  void showInPlaceNotices(const QJsonObject& answer);
  // This tab's document lent to `borrower`'s Edit in Place, and given back.
  void lendForInPlace(MainWindow* borrower);
  void returnFromInPlace(rust::Box<Document> document);
  // While lent (GitHub mitcad/Mitcad#1150, mitcad#3411): not the whole
  // window is disabled but every control in it except the document tabs'
  // place in its top row and the message band (the Docked status line's
  // message and its button), so that the tabs, their × and the lent
  // notice's Show action still take clicks; none of its commands is
  // available (isAvailable), by key either. m_lentDisabled: the widgets
  // disabled for it, enabled again on return.
  void disableLentContent();
  void enableLentContent();
  QList<QPointer<QWidget>> m_lentDisabled;
  // The lent notice with its Show <holder> action, which presents the
  // window that edits the design in place (WindowManager::present); posted
  // when lent and again whenever the lent design is shown, gone on return.
  // `refused`: a close or a replacement refused while lent, as a warning
  // that says why (lentReason), with the same action.
  void showLentNotice(bool refused = false);
  bool m_lentNoticeRefused = false; // a refusal shown: the notice's level from then on
  void showInPlaceBorrower();
  static QString lentNoticeSource(); // the notice's MessageEntry::source
  // Why this tab takes no change or close while its design is edited in
  // place elsewhere; empty when it is not.
  QString lentReason() const;
  // A request for the edit lock of `path`, edited in place (mitcad#2397):
  // the window that edits it (this one, or the borrower of this tab's
  // design; null when none), whether it has unsaved edits, and the mode
  // ended for the hand-over as `how` says (LockController::Host).
  MainWindow* inPlaceEditorOf(const QString& path);
  bool inPlaceModifiedFor(const QString& path);
  bool endInPlaceFor(const QString& path, InPlaceEnd how);
  QLabel* m_rendererLabel = nullptr;
  FloatingLayout* m_floating = nullptr; // the central widget in Floating chrome
  GlassCard* m_commandCard = nullptr;

  Mode& m_mode = m_documentSession->state().mode;
  bool& m_commandInSketch = m_documentSession->state().commandInSketch;
  bool m_openingToolPanel = false; // openToolPanel starts its command (mitcad#6990)
  QPointer<CommandSession>& m_session = m_documentSession->state().activeCommand;
  QString& m_lastCommand = m_documentSession->state().lastCommand;
  QString& m_lastSketchCommand = m_documentSession->state().lastSketchCommand; // mitcad#2659
  QString& m_lastDrawingCommand = m_documentSession->state().lastDrawingCommand; // mitcad#4632
  QHash<QString, PanelSettings>& m_repeatSettings = m_documentSession->state().repeatSettings;
  // The command Repeat starts now (repeatCommand): its panel starts from
  // m_repeatSettings (mitcad#1686).
  QString m_repeatCommand;
  // Called when the running command ends (startCommand).
  std::function<void(bool committed)>& m_commandFinished = m_documentSession->state().commandFinished;
  Selection& m_selection = m_documentSession->state().selection;
  QString m_loggedFeatureFaces = QStringLiteral("none"); // the selected features' faces (UI tests)
  // The lines of features' inputs read since the scene was last refreshed,
  // by feature uid (mitcad#957, featureInputLines), and the selected
  // features' inputs as last logged (UI tests).
  struct FeatureInputLines {
    TopoDS_Shape lines; // in the component's coordinates; null: none kept
    int edges = 0;
  };
  mutable QHash<QString, FeatureInputLines> m_featureInputLines;
  QString m_loggedFeatureInputs = QStringLiteral("none");
  // The joint row under the pointer (a Feature item; invalid: none) and
  // the joint highlight's log lines last logged (mitcad#523).
  SelectionItem m_jointHover;
  // The browser row whose bodies the view highlights (mitcad#1022,
  // previewBodies; its path, empty: none).
  QString m_browserHoverRow;
  // The datums query supplies the Browser overlay even when a datum is hidden.
  QHash<QString, QJsonObject> m_browserDatums;
  BrowserNode m_browserHoveredDatum;
  QString m_loggedBrowserDatum = QStringLiteral("none");
  void refreshBrowserDatumHover();
  QString m_loggedJointHighlight = QStringLiteral("none");
  // The joints drawn by their eyes as last logged, and the drawn joint the
  // view's pointer is on (its uid and placing occurrence; an invalid item:
  // none), mitcad#4351.
  QString m_loggedDrawnJoints; // empty until the first is logged, "none" too
  SelectionItem m_viewJointHover;
  QString m_loggedJointCard;
  // The idle card's text as last logged ("Idle card: …", for UI tests:
  // mitcad#1741).
  QString m_loggedIdleCard;
  // Its measurements of faces, edges and bodies as last logged ("Idle card
  // measurements: …", mitcad#2787).
  QString m_loggedIdleMeasurements;
  // Its totals as last logged ("Idle card totals: …", mitcad#4624).
  QString m_loggedIdleTotals;
  // Its values between two picks as last logged ("Idle card between: …",
  // mitcad#6968).
  QString m_loggedIdleBetween;
  // Preferences › Display › Selection card (mitcad#4624): the lines the
  // card shows, followed at once (SelectionCardFieldsNotifier); and how the
  // last properties answer writes masses (idleMassText).
  SelectionCardFields m_cardFields;
  bool m_idleMassImperial = false;
  std::optional<int> m_idleMassDecimals;
  // What the sketches lie on (mitcad#4296, sketchPlaneLine), by sketch uid;
  // cleared with each refresh of the design. The idle card's lines last
  // logged ("Idle card sketch plane: …").
  QHash<QString, SketchPlaneText> m_sketchPlaneTexts;
  QHash<QString, SketchPlaneText> m_lastSketchPlaneTexts; // before the last change
  QString m_loggedIdlePlane;
  // A body's print bed face shown while a face's context menu is open
  // (mitcad#731; invalid: none).
  SelectionItem m_printBedShown;
  mutable QString m_loggedMoveFaceCard; // the Move Face card's line last logged (mitcad#531)
  // The view's faces in appearances of their own last logged (displayBodies,
  // mitcad#5754; UI tests).
  mutable QString m_loggedFaceLooks = QStringLiteral("none");
  bool m_originVisible = false; // Create Sketch asks for a plane (mitcad#844, mitcad#1030)
  // keepOriginClearOfCards (mitcad#1990): armed for the pick, the view's own
  // move to the planes running, the faces' pick places to log once it rests.
  bool m_originClearArmed = false;
  bool m_originClearMoving = false;
  bool m_originClearLogPicks = false;
  bool m_constructionHidden = false; // an input hides it (mitcad#394)
  // Occurrences an inspection draws elsewhere, left out of the view
  // (Inspection::hides, mitcad#4533; setOccurrencesHidden).
  QStringList m_occurrencesHidden;
  // Where an inspection's motion has the occurrences, by their paths
  // (showMotionPose, mitcad#7238), and the view's bodies without it: the
  // view shows the design as it is while the first is empty. placeAtPose
  // puts bodies there.
  QHash<QString, gp_Trsf> m_motionPose;
  std::vector<BodyDisplay> m_motionPoseBase;
  void placeAtPose(std::vector<BodyDisplay>& bodies) const;
  std::vector<SketchEntityDisplay> m_sketchDisplay;
  // The sketches whose entities m_sketchDisplay has all of (the Sketch
  // Palette's filter left none out), each with the occurrence that places
  // it and that placement (none: in its own place), and the document's
  // revision when showSketches read them (mitcad#5335): a sketch picked
  // whole is highlighted from those shapes while the revision and its
  // placement stay, without reading the sketch and making its entities'
  // signatures again (0.4 s for a dense drawing's row clicked). A
  // component's sketch too, placed as the view draws it (mitcad#5833: a
  // drawing inserted into a component's sketch read it again).
  struct WholeSketchShown {
    QString occurrence;
    gp_Trsf placement;
  };
  QHash<QString, WholeSketchShown> m_sketchDisplayWhole;
  qint64 m_sketchDisplayRevision = -1;
  // The compound of a sketch picked whole from m_sketchDisplay, at the
  // occurrence given (empty: in its own place), while it is shown there as
  // the document's revision and the placement still are; nothing otherwise
  // (read from the model then, itemShape).
  std::optional<TopoDS_Shape> shownWholeSketch(const QString& uid, const QString& occurrence) const;
  // Set by enterSketch for its refresh (mitcad#5335): the sketch it has
  // just loaded is not reloaded by that refresh.
  bool m_sketchJustLoaded = false;
  // Counts enterSketch's calls, so that a fit put off by one entry is not
  // made in a later one (mitcad#8197).
  int m_sketchEntries = 0;
  // The shapes of each shown 2D sketch's entities as showSketches last
  // built them, by sketch (mitcad#4813 for the edited one: a drag's step
  // builds only the entities it changed; every shown sketch since
  // mitcad#4966: a refresh, and the start of the sketch's edit, build only
  // what changed, not the tens of thousands of curves of an inserted
  // drawing). What the last showSketches built and kept of the edited
  // sketch, for its "Timing refresh sketch entities" line.
  QHash<QString, SketchShapeCache> m_shownSketchShapes;
  QString m_sketchEntitiesBuilt;
  QString m_loggedSketches; // the sketches whose curves are shown (UI tests)
  QString m_loggedSketchPlaces; // and the occurrences of components' finished ones (mitcad#4455)
  QString m_loggedEditedSketchPlace; // and where the edited one is (mitcad#6125)
  // A sketch on a curved face's curves and their lengths on the face, as
  // last logged, by sketch (mitcad#1768, UI tests).
  mutable QHash<QString, QString> m_loggedFaceCurves;
  // The sketches a command shows for its time (mitcad#546;
  // view/CommandSketches.hpp): an edited feature's, as if their light bulbs
  // were on; MainWindowVisibility.cpp.
  CommandSketches m_commandSketches;
  // A refresh of the scene drew the profiles and sketches since the
  // command's sketches began (mitcad#5397): an edit's roll-back did, and
  // its start does not read and draw them again (showStartingSketches).
  bool m_commandSketchesDrawn = false;
  // A feature command starts (before its session: an edit's roll-back
  // refreshes the scene with them); it ended: `ended` is what it showed,
  // taken out of m_commandSketches before the scene's refresh, and this
  // logs what each sketch went back to.
  // `chosen`: the sketch an input holds as the command's
  // (InputDef::showsSketch, mitcad#5378).
  void beginCommandSketches(const QString& editUid, const Selection& items, const QString& command,
                            const QString& chosen = QString());
  void endCommandSketches(CommandSketches ended);
  // A session started: a new command's sketches are those of the profiles,
  // curves and points its selection inputs start with (selected before it,
  // or its default such as the newest profile), and the sketch of an input
  // that shows its sketch; the view shows them.
  void showStartingSketches(const CommandSession& session);
  // The sketch a session's input holds as the command's
  // (InputDef::showsSketch, mitcad#5378: Extrude's Sketch), empty for
  // none; whether it has such an input (`has`).
  static QString commandSketchOf(const CommandSession& session, bool* has = nullptr);
  // CommandHost: the picks of a session's input changed; the sketches
  // shown for the command follow its sketch input (mitcad#5378,
  // CommandSketches::follow), the view's regions and curves with them.
  void picksChanged(const CommandSession& session) override;
  // CommandContext: the light bulb and View › Show (mitcad#5378).
  bool sketchDrawn(const QString& sketch) const override { return m_snapshot.isDrawn(sketch); }
  // CommandContext: what the pick tests keep of a sketch (mitcad#6628).
  std::optional<ModelState> modelState() const override { return m_documentSession->modelState(); }
  // Whether the view shows a sketch: its light bulb (the model's
  // `visible`), or the running command uses it.
  bool sketchShown(const QString& sketch) const;
  // The shown bodies' middles ("F3.b0 in O1"), and those of their shapes.
  QVector<QPair<QString, gp_Pnt>> m_bodyCenters;
  QHash<const void*, gp_Pnt> m_localCenters;
  // How long the last refreshScene's parts took, in ms (mitcad#4561): the
  // bodies shown, the sketches' profiles, their entities, the datums and
  // the browser; an open's line names them within its view time. Of the
  // bodies' part (mitcad#4664): listing them from the model (modelBodies)
  // and the view drawing them (OcctViewer::setBodies); the rest is their
  // middles, caps, threads and forms.
  struct RefreshTimes {
    qint64 bodies = 0;
    qint64 bodiesListed = 0;
    qint64 bodiesDrawn = 0;
    qint64 profiles = 0;
    qint64 sketches = 0;
    qint64 datums = 0;
    qint64 browser = 0;
  };
  RefreshTimes m_refreshTimes;
  QString m_loggedBodies;
  QString m_loggedBodyPlaces;
  // What the places logged last were worked out for (mitcad#2997): the
  // middles' change (counted), the camera's (OcctViewer::cameraChanges),
  // the view's place in the window and its size. A frame that moved none
  // of them (a sketch tool's preview) works out no places.
  quint64 m_bodyCentersChanges = 0;
  std::optional<std::tuple<quint64, quint64, QPoint, QSize>> m_bodyPlacesFor;
  // The camera's change, the view's place and its size the sketch entities'
  // places were logged for; none while no input takes sketch entities.
  std::optional<std::tuple<quint64, QPoint, QSize>> m_sketchPlacesFor;

  // A component being dragged (mitcad#55).
  struct OccurrenceDragState {
    QString path;    // the occurrence that moves, uids from the root
    QString name;    // its name, for the log
    gp_Trsf parent;  // where its parent component is in the design
    gp_Pnt grabbed;  // the point dragged, in the parent's coordinates
    gp_Pnt target;   // where it was dragged to, in the parent's coordinates
    OcctViewer::BodyPoses bodies; // as shown when the drag began
    QString contact; // the contact that stops it now (mitcad#454), if any
    // Contact-checked drags (mitcad#3048): where the last preview pulled
    // the grabbed point to (its `reached`, parent's coordinates), from
    // which the next preview and the release check the contact sets; when
    // the next preview is asked for; which drag this is, for a preview's
    // answer that comes after it.
    gp_Pnt reached;
    DragPreviewTurn preview;
    quint64 serial = 0;
    // The model's refusal of the last preview (mitcad#3345), shown once.
    QString refused;
    // A pose's drag (mitcad#3494): the occurrence follows the pointer
    // freely, shown moved at once, and the release poses it.
    bool pose = false;
    // A joint drag that keeps nothing (mitcad#5279, DragAnswer::viewOnly).
    bool viewOnly = false;
    // Several selected components posed together (mitcad#5418,
    // DragAnswer::group): each follows the pointer, and the release poses
    // each by the same translation; empty for one.
    QStringList group;
    // The pointer's ray in the parent's coordinates (mitcad#4053): a joint
    // drag keeps the grabbed point on it where the joints let it; and the
    // pointer in the view (logical pixels), for the log.
    std::optional<std::pair<gp_Pnt, gp_Dir>> ray;
    QPointF pointer;
  };
  std::optional<OccurrenceDragState> m_drag;
  quint64 m_dragSerial = 0;
  // Warn after dragging a component (mitcad#6028, GitHub
  // mitcad/Mitcad#1863; Preferences › General, off by default): a drag in
  // the view that moved components and was kept posts a warning with how
  // far they moved from where that drag started, and a button that puts
  // them back. A kept drag along joints: Undo, while its step is the
  // design's state (the `document` query's `revision` and `undo` as they
  // were after it); a pose: Reset Pose, or Put Back when one of them was
  // posed before the drag (mitcad#6065), while the posed components are
  // where the drag left them (those posed before the drag posed back by
  // the drag's translation, the others' pose reset). The design
  // (m_mcpDocumentId) and that state are checked again when it is
  // pressed; once they no longer match, the message and its button go
  // (followDragWarning, from refreshScene). Move/Copy, Pose Component…,
  // Esc, Play's drags and drags that moved nothing post none
  // (MainWindowJoints.cpp).
  struct DragWarning {
    QString design;        // m_mcpDocumentId when it was posted
    bool pose = false;     // Reset Pose or Put Back; else Undo of a kept drag
    qint64 revision = -1;  // a kept drag: the design's revision after it
    QString undo;          // a kept drag: its undo step's label
    QStringList paths;     // a pose: the occurrences posed
    QStringList wasPosed;  // a pose: those of them posed before the drag
    qint64 step = -1;      // a pose: the drag's step in the poses' history
    QHash<QString, gp_Trsf> after; // a pose: where the drag left them
    QString text;          // the message with the button
    QString tooltip;       // its button's, which tells the Docked status bar's button is this one
  };
  std::optional<DragWarning> m_dragWarning;
  // The occurrences a kept drag or a pose moved, from `before` (the
  // placements before the drag) to m_placements: the outermost of each
  // moved group (one inside an occurrence moved the same way is left out).
  QStringList movedOccurrences(const QHash<QString, gp_Trsf>& before) const;
  // The occurrence of the snapshot's tree at `path` (uids from the root),
  // or null.
  static const DocumentSnapshot::Occurrence* occurrenceAtPath(const QVector<DocumentSnapshot::Occurrence>& level,
                                                              const QString& path);
  // Posts the warning for `warning` (its kind and state set) when the
  // preference is on: `paths` moved, `primary` the dragged one, whose move
  // from `before` the message measures.
  void warnAfterDrag(DragWarning warning, const QStringList& paths, const QString& primary,
                     const QHash<QString, gp_Trsf>& before);
  bool dragWarningAvailable(const DragWarning& warning) const;
  void takeBackDrag();
  void followDragWarning();
  // A drag's preview as a `joint_drag` query in a job off the UI thread
  // (mitcad#3048), the mouse moves that came meanwhile merged into the next
  // one; and the answer shown, for the pointer at `pointer`.
  void queryDragPreview();
  void showDragAnswer(const QJsonObject& answer, const QPointF& pointer);
  QString m_dragHint; // the hover's drag hint shown (mitcad#150)
  // A joint being animated (mitcad#55): its definition, the motion and the
  // values to show; the document stays as it is. Its frames are the
  // joint solver's placements (`joint_poses`, mitcad#1701), else previews
  // (contact sets, a panel's motion), each shown when the clock says. It
  // plays back and forth until stopped (mitcad#1790), or once.
  struct JointAnimation {
    QString uid;  // the joint's; empty for a panel's motion
    QString name; // the joint's name, or the panel's motion's label
    QString motion;
    // A flexible occurrence the joint moves in, for it alone (mitcad#1805);
    // empty: the joint's own.
    QString occurrence;
    bool turn = false; // radians, else millimetres
    QJsonObject def;   // the joint's, or the panel's definition
    // Once: the frames in order. Back and forth: the sweep from the low end
    // to the high one, both included.
    QVector<double> frames;
    bool once = false;  // one pass (scripts): to one end, the other and back
    double start = 0.0; // where the motion was before the first frame
    double shownValue = 0.0; // the value shown last (where a contact held it)
    int last = -1;      // the frame shown last
    int index = 0;      // back and forth: the sweep's frame it is at
    int direction = 1;  // back and forth: towards the high end, or -1
    qint64 steps = 0;   // the frame times passed on the clock
    int passes = 0;     // back and forth: passes ended
    int passShown = 0;  // frames shown in the pass under way
    bool contactSaid = false; // the status bar said where a contact holds it
    QStringList selection; // the timeline's selection when it began
    qint64 revision = -1;  // the document's revision when it began
    OcctViewer::BodyPoses bodies; // as shown when it began
    QJsonArray poses; // per frame its `placements`; empty: previews
    // Its frames' poses are being solved in a job (mitcad#7018,
    // askAnimationPoses): no frame yet. Which animation that is, for an
    // answer that comes after it; where it moves for the user (`in`: a
    // flexible occurrence's name) and between what, for the log.
    bool posing = false;
    quint64 serial = 0;
    QString in;
    double low = 0.0;
    double high = 0.0;
    QElapsedTimer clock; // since it began
    int shown = 0;       // frames shown (those behind the clock skipped)
    int previews = 0;    // frames computed as previews
    // A panel's motion (mitcad#1790): its panel, set aside meanwhile, and
    // the panel's inputs when it began.
    std::optional<DocumentHost::PanelMotion> panel;
    QPointer<CommandSession> session;
    QByteArray inputs;
    // The panel's value field that had the keyboard as it began (or last
    // looked at): a field that takes it and moves the preview (a joint's
    // Minimum, Maximum or Rest Value, mitcad#5096) stops it.
    QString focused;
  };
  std::optional<JointAnimation> m_animation;
  quint64 m_animationSerial = 0;
  void askAnimationPoses();
  void animationPosesAnswered(const QJsonObject& answer, const QString& error);
  static QString animationPosesJob(); // its label
  QTimer* m_animationTimer = nullptr; // the next frame (not the tests' sync)
  // A motion preview's placements (Animate Joint, a study's playback;
  // mitcad#454) shown on `bodies`, the bodies as shown before it. A
  // playback's frame is a PlaybackPose (View › Turntable turns on,
  // mitcad#3568); a component's drag passes Design and ends it as before.
  // A nested copy among them stays on its sheet (mitcad#3758).
  // The view gets only the bodies that moved (mitcad#7018).
  void showPreviewPlacements(const QJsonObject& report, const OcctViewer::BodyPoses& shown,
                             OcctViewer::BodiesUpdate update);
  // The Motion Study panel (mitcad#454), while it is open, and the bodies
  // as shown when it opened.
  QPointer<QDialog> m_motionStudy;
  OcctViewer::BodyPoses m_motionBodies;
  // The text of a contact that stopped a motion (the model's `contact`):
  // "Body2 (Pin:1) and Body3 (Wall:1) in Contact1".
  static QString contactText(const QJsonObject& contact);

  // Sheet metal (mitcad#210, MainWindowSheet.cpp): the SHEET PARTS tab
  // with Edit Sheet Rules and Show Flat Pattern in its sections
  // (mitcad#1778), and Export Flat Pattern; the sheet-metal body the
  // selection stands for (else the only one, or the first with a Flat
  // Pattern when `flat`), and the bodies shown flat.
  void registerSheetActions();
  // The Make tab (mitcad#1049, MainWindowMake.cpp): the Annotate group's
  // panels (registered before the View commands, so that the Annotations
  // window comes last in the group), the Material tool's entry (the
  // Material tool, mitcad#1059) and Export Face as DXF…; an Annotate panel's annotation added from its picks (`kind`
  // "dimension" or a leader's, `extra` the command's own fields), one undo
  // step outside the panel's range.
  void registerAnnotateCommands();
  void registerMakeCommands();
  bool addAnnotationFrom(const CommandState& state, const QString& kind, const QJsonObject& extra);
  // An Annotate panel's add_annotation (MainWindowMeasurements.cpp,
  // mitcad#1097): its picks with `kind` (or the model's for "dimension")
  // and `extra`, without the view; empty, with why in `why`, when the
  // picks give none. Its preview and its Add run the same command.
  static QJsonObject annotationCommand(const CommandState& state, const QString& kind, const QJsonObject& extra,
                                       QString* why = nullptr);
  // An Annotate panel's preview (CommandDef::acceptPreview): the
  // annotation `asked` would add, placed by the model in the view as it
  // is (add_annotation with "preview": true) and drawn dimmed; none for an
  // empty command. Why the model draws none, empty when it is shown. Logs
  // "Annotation preview: <name> <kind>" or "Annotation preview: none[:
  // why]". It follows the view's direction while the panel is open.
  QString previewAnnotation(const QJsonObject& asked);
  // The camera rested: a preview placed in another direction is computed
  // again through its panel.
  void followAnnotationPreviewView();
  QJsonObject m_annotationPreview;     // the command previewed, without the view
  QJsonObject m_annotationPreviewView;  // the view's direction and up it was placed in
  QString m_loggedAnnotationPreview;    // "Annotation preview: …" as last logged
  // Export Face as DXF… of a planar face (mitcad#1049): its body's outline
  // seen along it, or with `faceOnly` the face's own outline (This face
  // only, mitcad#5281), to a DXF file the user names; false when cancelled
  // or refused (its panel then stays open, mitcad#1963).
  bool exportFaceDxf(const SelectionItem& face, bool faceOnly = false);
  // Whether Export Face as DXF… takes the face, in its panel and the
  // face's right-click (mitcad#4205): a flat face, or one the model lays
  // flat by its surface (a cylinder, a cone, an oblique cone: the body's
  // face through geometry::develops_flat); and what a click on another
  // face says, in words true for it (curved two ways only where it is).
  bool exportsAsDxf(const SelectionItem& item) const;
  QString faceDxfRefusal(const SelectionItem& item) const;
  // Nest Flat Patterns… (Laser, mitcad#2553): the sheet-metal parts
  // chosen with their copies onto a new or a design's cut sheet, nested,
  // in one undo step; the cut sheet then opens. Logs "Nest Flat Patterns:
  // <n> part(s) on <cut sheet>, <w> warning(s)".
  void nestFlatPatterns();
  // Convert Solids to Sheet Parts… and Saw Plan… (saw/SawTools.hpp): the
  // selected bodies checked first; a new plan opens. The bodies of the
  // dialogs' chosen rows are highlighted in the view.
  void convertSolidsToSheetParts();
  void newSawPlan();
  void hoverSheetPartBodies(const QStringList& bodies);
  // The selected body's card on the Make tab: made with the idle page,
  // shown and filled by updateMakeCard (logged "Make card: <summary>" or
  // "Make card: none"); its edits set the design's printer, or the
  // material, the process or a print value on the body, one undo step
  // each.
  MakeBodyCard* createMakeCard();
  void updateMakeCard();
  // The card's material chosen by its picker key (mitcad#1411): given to
  // the body as Send to Slicer's material rows give it
  // (bodyMaterialCommands), a library's copied into the design in the same
  // undo step. Logs "Make card material of <body>: <id>".
  void setMakeCardMaterial(const QString& key);
  // The Material picker's Edit materials…: the Materials window on the
  // body's material. Logs "Make card Edit materials… of <material>
  // (<body>)".
  void openMakeCardMaterials();
  // The card's printer (`kind` printer: the design's, on its root) or
  // process (the body's) chosen by its picker key (mitcad#1239), a
  // library's copied into the design in the same undo step.
  void setMakeCardProfile(const QString& kind, const QString& key);
  // A value typed or chosen on the card, or `added` by Add Print Value…, set
  // on the body: one undo step. 100 % infill in a pattern that does not work
  // at it sets Rectilinear in the same step and says so (mitcad#7719). Logs
  // "Make card <name> set: <value>" (or added), then "Make card <name> set
  // with it: <value>"; false when it was refused.
  bool setMakeCardValue(const QString& set, const QString& key, const QJsonValue& value, bool added);
  // Add Print Value… (mitcad#1178): the picker of the settings the body can
  // take as its own; the one chosen is set on the body at the value it
  // prints with now (one undo step), or added to the card without a value
  // when it has none, its field focused and a choice's list opened. A body
  // value's remove button clears it on the body (remove_property, one undo
  // step).
  void addMakeCardValue();
  void removeMakeCardValue(const QString& set, const QString& key, const QString& name);
  // The card's Send to Slicer (mitcad#1377): the command started as its
  // ribbon button starts it (trigger), on the card's body alone (a face,
  // edge or vertex selected stands for it), so that its Bodies holds only
  // that body. Logs "Make card send to slicer: <body>".
  void sendMakeCardToSlicer();
  // The Make card's print appearance (mitcad#6169): the Print Appearance
  // tool on the card's body. Logs "Make card print appearance: <body>".
  void editMakeCardPrintAppearance();
  // Print Appearance (mitcad#6169, MainWindowPrintAppearance.cpp), a card in
  // 3D Print's Prepare group, and what it keeps while it is open.
  CommandDef printAppearanceCommand();
  bool printAppearanceOpen() const;
  // The library's textures or the appearances changed beside the card: it
  // reads them again.
  void printAppearanceTexturesChanged();
  // The set of an appearance on the picked faces whose height image its
  // source has and the design has not; an invalid one for none.
  LibraryTextureSet heightImageToFetch(const PrintAppearanceCard& card) const;
  // Asks the model for the relief the card's inputs give, as reads in the
  // background that give way to everything else, and takes the answers:
  // the view's first, then whether the print can have it (mitcad#6519).
  void askPrintAppearance();
  void printAppearanceAnswered(const QByteArray& key, const QVector<QJsonObject>& answers, const QString& error);
  std::shared_ptr<PrintAppearanceCard> m_printAppearance;
  // Whether any of the bodies has a print appearance (Send to Slicer's
  // Print Textures).
  bool hasPrintAppearance(const QStringList& bodies) const;
  // The card's On the bed and Lay Flat (mitcad#2910): the body's print
  // orientation set to a side down (`side` as makeCardSideDown names it)
  // or taken away ("automatic"), or to the planar face of it that is
  // selected (set_print_orientation, one undo step). Log "Make card on the
  // bed: <side> (<body>)" and "Make card lay flat: <face> (<body>)", or
  // "… refused: <error>".
  void setMakeCardOrientation(const QString& side);
  void layMakeCardFlat();
  // The Browser's markers on the Make tab: the bodies whose material or
  // print settings differ from their component's; none on another tab.
  void updateMakeMarkers();
  QJsonObject sheetBody(bool flat) const;
  void toggleFlatPattern(const QString& body);

  // The sketch being edited (sketch mode).
  bool& m_sketchExisting = m_documentSession->state().sketchExisting;
  int& m_sketchEnterDepth = m_documentSession->state().sketchEnterDepth;
  int& m_sketchRestoreMarker = m_documentSession->state().sketchRestoreMarker;
  // The occurrence path sketch mode shows the sketch at (mitcad#505;
  // empty: the root): its frame and curves are placed by it once.
  QString& m_sketchOccurrence = m_documentSession->state().sketchOccurrence;
  // The revision as the sketch was entered, and Esc's hint given
  // (mitcad#1623, escapeSketch).
  qint64& m_sketchEnterRevision = m_documentSession->state().sketchEnterRevision;
  bool& m_sketchEscHinted = m_documentSession->state().sketchEscHinted;
  // A new sketch's creation step (mitcad#2225, mergeSketchSteps).
  QString& m_sketchCreation = m_documentSession->state().sketchCreation;

  // The open sketch's name in the Sketch Palettes' title row (mitcad#6699,
  // MainWindowSketchName.cpp): what the field shows, the name typed kept
  // until Finish Sketch, which gives it in the edit's one undo step
  // (giveSketchName: the name given, else empty), and Cancel Sketch, which
  // drops it. dropSketchName: Undo with nothing else done in the sketch
  // takes the typed name back; false without one. The keyboard is the
  // view's as a sketch opens (keepKeyboardInView), not the field's.
  void setUpSketchName();
  FeatureName openSketchName() const;
  void refreshSketchName();
  QString giveSketchName(const QString& uid);
  bool dropSketchName();
  void keepKeyboardInView(const QWidget* palette);
  std::optional<QString>& m_sketchNameTyped = m_documentSession->state().sketchNameTyped;
  // The default name last asked, and what for.
  mutable QString m_sketchDefaultName;
  mutable QString m_sketchDefaultNameKey;

  // Sketch selection filters (mitcad#217, MainWindowSelection.cpp): the
  // three-state filter of sketch mode, Project's context while it runs, the
  // SKETCH tab's Selection Filter control, and what they do to picks. The
  // SOLID tab's filters (m_filterActions) are separate and stay as they are.
  void setUpSelectionScope();
  // The SKETCH tab's control: an action whose menu holds the panel.
  QAction* createSketchFilterAction();
  // The context the control shows and changes: the running command's
  // (Project's), else the sketch's while a sketch is edited; null else.
  SelectionScope* activeSelectionScope();
  // Sketch mode's picks through the sketch filter (none while a tool draws).
  void applySketchScope(bool drawing);
  // The row of the edited sketch's own curve or point: ordinary,
  // construction or projected (centre lines are ordinary: they bound
  // profiles).
  FilterRow sketchRowOf(const SelectionItem& item) const;
  // What a window in sketch mode selects: what the view took (every kind
  // the filter lets a window take) and the dimensions and the constraints
  // it holds whose own row is a cross.
  Selection sketchWindowItems(const Selection& items) const;
  // A command starts or ends: a command with a selection filter context
  // (Project in sketch mode) shows its own rows in the control while it
  // runs; the sketch's come back as they were, on OK and on Cancel.
  void beginCommandScope(const CommandDef& def);
  void endCommandScope();
  // A row of the control changed (`what`: "<row> <state>" or "reset").
  void selectionScopeChanged(const QString& what);
  // For UI tests (MITCAD_LOG_EDGE_PLACES): where a click hits each body edge,
  // in sight and behind faces ("Sketch pick edge F1.b0/<edge> visible at
  // x,y"), once the camera rests in sketch mode.
  void logSketchPickPlaces();
  SelectionScope m_sketchScope = SelectionScope::sketch();
  std::optional<SelectionScope> m_commandScope;
  QAction* m_sketchFilterAction = nullptr;
  SelectionFilterPanel* m_selectionFilterPanel = nullptr;

  // The debug log (mitcad#269, MainWindowDebugLog.cpp): Help > Open Log
  // Folder; the header's facts (the open design, the graphics); "Debug log
  // on" in the project indicator, whose menu then has Open Log Folder and
  // Turn Off Debug Log.
  void registerDebugLogCommands();
  // The chat panel (mitcad#947, agent/MainWindowChat.cpp): View › Chat
  // (view.chat), a card on the right edge of the Floating layout or a dock
  // of the Docked one; its conversation follows the open design.
  void registerChatCommands();
  void createChat();
  void setChatShown(bool shown);
  void noteChatDocument();
  // Save Conversation to Model (mitcad#3289, agent/MainWindowChat.cpp): the
  // chat's snapshot saved in a single-file design's own file with Save, or
  // for a design in a project in a single-file copy outside it that the
  // user chooses (ChatHost::saveConversation).
  bool saveConversationToModel(const QJsonObject& snapshot, QString* where, QString* error);
  // The agent indicator's Outgoing connections (mitcad#1299): the chat's
  // agents found, each with its state and whether the panel offers it, and
  // turning one on or off.
  QList<mcp::OutgoingAgent> chatOutgoingAgents() const;
  void offerChatAgent(const QString& id, bool offered);
  // Suggest with AI in the Start page's publish forms (mitcad#2609): the
  // chat's agent takes a message now; the agent looked for once, as the
  // panel does when it first opens; the chat shown (beside the Start page)
  // with a message and its context for the agent.
  bool chatReady() const;
  void lookForChatAgent();
  // `attachView`: the 3D view goes with it; `pictures`: PNG images that go
  // with it (Refine with AI's screenshot of Send Feedback, mitcad#2626).
  void askChat(const QString& text, const QString& context, bool attachView = true,
               const QList<QByteArray>& pictures = {});
  // The publish form that asked is done (published, canceled or closed):
  // the chat goes again when askChat showed it (mitcad#2628 follow-up);
  // `form` names the form in the log (Send Feedback's too, mitcad#2626).
  void endChatAsk(const QString& form = QStringLiteral("publish form"));
  // Where the chat's panel or card is on the screen (null while hidden):
  // Send Feedback's form moves off it when Refine with AI shows the chat
  // (mitcad#2626).
  QRect chatArea() const;
  // A picture attached to the chat's message, from its thumbnail's menu
  // (mitcad#3438): Add Comment's panel with it among the comment's images
  // (MainWindowComments.cpp), or Image Reference's with it as the Image
  // (MainWindowImageReferences.cpp); the panel's OK is the one undo step.
  // A panel of another command open: a message says to finish it first.
  void addChatPictureToComment(const QByteArray& bytes, const QString& name);
  void addChatPictureAsImageReference(const QByteArray& bytes, const QString& name);
  bool m_chatAskOpened = false;
  agent::ChatController* m_chat = nullptr;
  agent::ChatPanel* m_chatPanel = nullptr;
  QPointer<QWidget> m_chatContainer;
  // The AppKit frontend's Chat card (mitcad#1075): the hidden panel
  // presented through the bridge, shown and hidden with View › Chat.
  bool m_nativeChatShown = false;
#ifdef MITCAD_MACOS_NATIVE_UI
  void createNativeChat();
  std::unique_ptr<NativeWidgetView> m_nativeChatForm;
#endif
  void createDebugLog();
  void debugLogChanged(bool running);
  void openLogFolder();
  QAction* m_debugLogOff = nullptr;

  // AI assistant content (mitcad#5776, agent/MainWindowAgentContent.cpp):
  // Design Instructions… and Review AI Assistant Content… (commands
  // assistant.design_instructions, assistant.review_content), the notice of
  // content waiting for review, the chat's Instructions view, a comment
  // the user shares while writing it, and Open Without AI Instructions.
  void registerAgentContentCommands();
  // `force`: an approval changed; otherwise only when the design or the
  // project's marker changed.
  void refreshAgentContent(bool force = false);
  void showAgentContentReview();
  // {"project": {"status", "text", "available"}, "design": {…}}: every
  // scope's full text for the user's own eyes, with what assistants get.
  QJsonObject agentInstructionsView();
  // A comment or a reply the user just wrote with Share with AI
  // assistants: approved as written (`item`: comment:C3, reply:C3/2).
  // Whether it is approved now; when not, the user was told.
  bool shareOwnComment(const QString& item);
  // Add Comment's OK and Share with AI (mitcad#7113): the comment that
  // `command` (add_comment) added, by the id in the model's `answer`,
  // approved as it was sent, text and images; one that reads otherwise now
  // is not, and waits for the review as any other.
  void shareAddedComment(const QJsonObject& command, const QJsonObject& answer);
  // The comments query's answer for every status; empty while busy.
  QJsonObject agentCommentsAnswer();
  // The pieces of the Notebook for the review (mitcad#8137).
  QJsonObject agentNotebookPieces();
  // An image of a comment or of its replies, from the design only (the
  // review shows it, mitcad#6100); empty when it cannot be read now.
  QByteArray agentCommentImage(const QString& comment, const QString& image);
  // The project's instructions, read again when the marker changed.
  QString agentProjectInstructions();
  // Before a MitCad Cloud working copy at `root` opens (`design` one of its
  // designs, or empty for the project): instructions not written on this
  // computer and not approved are shown to the user first, who may open it
  // without AI instructions, disabled for that design, or for each design
  // of the project not open now (mitcad#6100). False: not opened.
  bool confirmCloudInstructions(const QString& root, const QString& design);
  QString m_agentUnsavedKey;
  QString m_agentDesignSource;
  QString m_agentDesignText;
  QString m_agentProjectRoot;
  QString m_agentProjectText;
  qint64 m_agentProjectStamp = -1;
  QString m_agentNoticeKey;
  QByteArray m_agentSnapshot;
  bool m_agentRefreshQueued = false;
  QPointer<QDialog> m_agentReview;

  // Change Parameters while a sketch or a feature is edited (mitcad#564,
  // MainWindowParameterEdits.cpp): SKETCH > MODIFY's entry, the table
  // opened beside the edit (its close goes back to it), the panel's title
  // row button, the sketch's dimensions logged after a change.
  void registerParameterEditCommands();
  void openParameterTable(bool activate = true);
  void parameterTableClosed();
  // The Parameters window open again in the next design (mitcad#6701,
  // GitHub mitcad/Mitcad#1933): parameters/open keeps whether the user left
  // it open; a window whose design is new to it (a new window, one that
  // installDocument gave another design, an untitled one shown from the
  // Start page) opens its own once, when the design is loaded and shown.
  // queueParameterTableReopen asks for it after the current event, wherever
  // the design may have come on the screen.
  void rememberParameterTableOpen(bool open);
  void queueParameterTableReopen();
  void reopenParameterTable();
  bool m_parameterTableDue = true;     // not asked yet for this design
  bool m_parameterTableQueued = false; // reopenParameterTable is on its way
  void addParametersButton(CommandPanel& panel, const CommandDef& def);
#ifdef MITCAD_MACOS_NATIVE_UI
  void addParametersButton(NativeCommandForm& form, const CommandDef& def);
#endif
  // The panel's Help button, last in its title row: the User Guide at the
  // command's section (mitcad#4943, MainWindowPanelHelp.cpp).
  void addGuideButton(CommandPanel& panel, const CommandDef& def);
  // The card's settings button, before Help, for a command with settings
  // in Preferences (mitcad#5827, MainWindowPanelHelp.cpp).
  void addSettingsButton(CommandPanel& panel, const CommandDef& def);
  // Tab from the 3D view to the rows of the panel's answer when they have
  // commands (mitcad#7579, MainWindowPanelHelp.cpp).
  void addResultRowsTab(CommandPanel& panel);
  // The panel's tabs (CommandDef::tabs): the title row's button that turns
  // them on and off (one long list), the rail beside the card and the strip
  // over OK and Cancel (MainWindowPanelHelp.cpp).
  void addTabsButton(CommandPanel& panel);
  void addPanelTabs(CommandPanel& panel, QWidget& page);
  void logSketchDimensions(const QString& why);

  // The wait cursor (mitcad#268, MainWindowJobs.cpp): its idle recovery
  // after each job and every second; with MITCAD_TEST_WAIT_CURSOR the test
  // commands Leave Wait Cursor On (Test) and Nested Wait (Test).
  void createWaitCursorRecovery();
  void registerWaitCursorTestCommands();
  void nestedWaitForTest();

  // A project's web viewer (mitcad#423, web/MainWindowWeb.cpp): File >
  // Project > Web Viewer (`turnOn`) and Update Web Viewer write the current
  // project's web/ folder (every design's page, its thumbnail, designs.json,
  // the index) and record it as one version (turned on: with the project's
  // setting), by recordWebViewer (the version's id, or "").
  void registerWebViewerCommands();
  void writeWebViewer(bool turnOn);
  QString recordWebViewer(const QString& root, QJsonObject command, const QString& title);
  // Save (writeFile), before it records the version of the file at `path`:
  // in a project whose web viewer is on and updated on each Save, the
  // design's page from the open document, its thumbnail and the index
  // written; returns those files (and those removed) for the version. None
  // when the file did not change (unless `renamed`). `shown`: the view as
  // the save drew it, for the thumbnail.
  QStringList webViewerOnSave(const Project& project, const QString& path, const QString& author, bool renamed,
                              const QImage& shown);

  // Measure's history (mitcad#648, MainWindowMeasureHistory.cpp): the
  // measurements taken while the design is open (cleared when another
  // opens), shown in each Measure panel above its result; a row clicked is
  // measured again in the panel, a row whose picks are gone is grey.
  void addMeasureHistory(CommandPanel& panel, const CommandDef& def);
#ifdef MITCAD_MACOS_NATIVE_UI
  void addMeasureHistory(NativeCommandForm& form, const CommandDef& def);
#endif
  MeasureHistoryView* createMeasureHistory(const CommandDef& def, QWidget* parent = nullptr);
  void refreshMeasureHistory();
  // Marks the rows whose picks the view no longer has (not while the
  // model computes).
  void checkMeasureHistory();
  bool measureRowThere(const MeasureHistory::Row& row) const;
  void showMeasurement(int number);
  void clearMeasureHistory();
  MeasureHistory m_measureHistory;
  QPointer<QWidget> m_measureHistoryView;

  // Annotations (mitcad#649, mitcad#702; MainWindowMeasurements.cpp): the
  // Make tab's Annotate panels (mitcad#1049) add their picks as an
  // annotation in the plane the view suggests (add_annotation, a change
  // outside the panel's undo range); the shown ones are drawn in the view
  // after each refresh, and one kept is logged once the model lists it
  // ("Annotation kept: <name>").
  void followMeasurements();
  // The picks of a measurement's inputs ("a" and "b", "body_a" and
  // "body_b", or "sketch_a" and "sketch_b") as add_measurement takes them;
  // false (with the reason in `why`) when there are none or they are the
  // application's own (sketch curves and points).
  static bool measurementPicks(const QHash<QString, Selection>& inputs, QJsonObject& command, QString& why);
  QStringList m_measurementNames;           // the measurements' names at the last refresh
  bool m_measurementKept = false;           // a Keep waits for its measurement to be listed
  QString m_loggedMeasurements;             // "Annotations: …" as last logged
  bool m_loggedAnnotationsShown = true;     // "Annotations folder: …" (mitcad#2041) as last logged
  // The annotations scoped to the shown bodies and the feature being edited
  // (mitcad#3248, annotationsInView): the edit's feature and the list when
  // it began, set as an edit's panel starts and cleared as it ends, and
  // "Annotations in view: …" as last logged.
  void beginAnnotationEdit(const QString& feature);
  void endAnnotationEdit(const QString& feature);
  QString m_annotationEdit;
  QJsonArray m_annotationsBeforeEdit;
  QString m_loggedAnnotationsInView;

  // Annotations (mitcad#702, MainWindowAnnotations.cpp): the Annotations
  // window, the editor of one, Note… in the Measure panel, and what a
  // click, a drag, a double-click and a right click on one in the view do.
  // Each change is one undo step outside a panel's undo range, as a light
  // bulb's (runVisibilityCommands).
  void connectAnnotations();
  bool runAnnotationCommand(const QJsonObject& command, const QString& what);
  // `fromView`: opened from the view (a double-click, the context menu's
  // Edit…): a new colour drops its highlight (mitcad#6042).
  void editAnnotationNamed(const QString& name, bool fromView = false);
  void annotationMenu(const QString& name, const QPoint& global);
  void annotationMoved(const QString& name, bool line, double alongX, double alongY);
  // The view as add_annotation's `view` takes it: the direction it looks
  // along, its up and a pixel's size (mm) at its centre.
  QJsonObject annotationView() const;
  // A panel's one pick: one of the model's, which a note can point at;
  // with `sketchGeometry` (Add Annotation…'s, mitcad#5780) also a sketch's
  // curve or point.
  static bool notePick(const QHash<QString, Selection>& inputs, QJsonObject& pick, QJsonValue& at,
                       bool sketchGeometry = false);
  // A sketch's curve or point as a note's pick takes it (mitcad#5780:
  // `sketch` with `curve` or `point`, and its occurrence); null for
  // anything else.
  static QJsonValue sketchNotePick(const SelectionItem& item);
  // Add Annotation… on the one curve or point selected in the open sketch
  // (its idle context menu, mitcad#5780): the panel over the sketch, which
  // stays open, the item picked, pointing where it was right-clicked.
  void annotateSketchItem(const SelectionItem& item);
  // Whether the one pick is a feature a datum label or a frame can mark:
  // not a vertex or a datum point.
  static bool markablePick(const QHash<QString, Selection>& inputs);
  QPointer<QDialog> m_annotationsWindow;
  // A pick as add_annotation and edit_annotation take it (the measure
  // query's selection as fields, with its occurrence); null for what the
  // model does not measure (sketch curves and points).
  static QJsonValue measurementPick(const SelectionItem& item);

  // Datums and feature control frames (mitcad#702 phase 2;
  // MainWindowAnnotations.cpp): the Make tab's Datum Label and Feature
  // Control Frame put one on a leader to their pick (mitcad#1049); Add
  // Frame… in the Annotations window one under a dimension.
  void addFrameUnder(const QString& dimension);
  QStringList datumLetters() const;              // the design's datum labels' letters
  QJsonArray geometricCharacteristics() const;    // the model's geometric_characteristics
  // The annotations with the hidden ones measured too (mitcad#716: the
  // snapshot's leave them unmeasured), for the Annotations window and the
  // editor.
  QJsonArray measuredAnnotations() const;
  // An annotation's pick (its `a`, `b` or plane's `pick`) as the view's
  // item; none when the model's pick names nothing the view has.
  std::optional<SelectionItem> annotationPickItem(const QJsonValue& pick) const;
  QString describeAnnotationPick(const QJsonValue& pick) const;
  // The annotations highlighted (a row selected in the Annotations window,
  // one clicked in the view), the active ones: drawn in the selection's
  // colour, and what they are attached to outlined in it, points marked
  // (updateIdleView; a frame under a dimension: that dimension's picks),
  // logged as "Annotation picks highlighted: <name>: <pick>; …" for what
  // the view shows.
  void highlightAnnotations(const QStringList& names);
  void addAnnotationHighlights(std::vector<HighlightDisplay>& highlights);
  QString m_loggedAnnotationPicks;
  // The mesh faces outlined now, each with its lines in its own frame
  // (meshOutline, mitcad#6849).
  std::vector<std::pair<TopoDS_Shape, TopoDS_Shape>> m_annotationMeshOutlines;
  // The Delete key outside commands (mitcad#6677): deletes the active
  // annotations the view draws, one undo step. True when there were any,
  // also when the change was refused: the key is theirs, before the
  // geometry selected. m_deleteKeyTaken: so was the key held down, whose
  // repeats then delete nothing more.
  bool deleteActiveAnnotation();
  bool m_deleteKeyTaken = false;
  // After a refresh: an annotation no longer there or no longer drawn is not
  // active (a hidden one stays so while its row is selected in the open
  // Annotations window).
  void followAnnotationHighlight();
  // Picking an annotation's pick or plane again in the view (the editor's
  // Pick Again… and Pick…): the next click on a face, edge, vertex or datum
  // (a planar face or a datum plane for the plane) is that pick, one undo
  // step of edit_annotation, and the editor opens again; Esc cancels and
  // opens it again. Only outside commands and sketches. A frame taken from
  // under its dimension picks its `a` with `on: null` (`with`) in the same
  // edit.
  struct AnnotationPick {
    QString name;
    QString field; // a, b or plane
    QJsonObject with; // fields sent together with the pick
  };
  std::optional<AnnotationPick> m_annotationPick;
  void startAnnotationPick(const QString& name, const QString& field, const QJsonObject& with = {});
  // The click of the pick (true: the pick took it).
  bool annotationPicked(const Selection& items);
  bool cancelAnnotationPick();
  // Ends it without opening the editor again: undo, redo, a command, a
  // sketch or Create Sketch starting, another document.
  void endAnnotationPick();
  // After a refresh: ends it when its annotation is no longer there.
  void followAnnotationPick();
  // Takes the annotations' highlight away, and the window's rows with it:
  // the selection changed in the view, another document.
  void dropAnnotationHighlight();
  // The banner's text while an annotation's pick is waited for.
  QString annotationPickText() const;
  // The view's filter while it is.
  void applyAnnotationPickFilter();

  // Image references (mitcad#782; MainWindowImageReferences.cpp).
  void registerImageReferenceCommands();
  CommandDef imageReferenceCommand();
  // After a refresh: the shown images drawn in the view (their pictures
  // decoded once, by digest); a calibration whose image is gone or hidden
  // ends.
  void followImageReferences();
  // The places of the images being calibrated (UI tests: "Calibrate Image1
  // left at x,y", right, top, bottom: a tenth of the image in from its
  // edges, through its middle).
  void logImageCalibrationPlaces();
  // Ends a calibration; `cancelled` logs it.
  void endImageCalibration(bool cancelled);
  // Asks for the distance between the two points and calibrates.
  void finishImageCalibration(const QString& name, const ImagePoint& first, const ImagePoint& second);
  QHash<QString, QImage> m_imageReferenceImages; // by digest
  // HEIF images that no decoder here reads (mitcad#1304), by digest: told
  // once, not decoded again on each refresh.
  QHash<QString, bool> m_imageReferenceNoDecoder;
  ImageCalibration* m_imageCalibration = nullptr;
  // An image reference's picture, decoded from the design's copy (none
  // when it cannot be: said once for a HEIF image no decoder reads).
  QImage imageReferencePicture(const QString& name, const QString& sha256);
  // The image the Image Reference panel places, drawn where its values put
  // it while the panel is open (mitcad#1747): a new image's from its file,
  // an edited one's in place of the image (`editing`: hidden where it was).
  struct ImageReferencePanel {
    ImageReferenceShown image; // `name`: the edited image's, a new image's file name
    QString file;              // a new image's file; empty when editing
    bool editing = false;
  };
  // None: the panel closed (or has no place for it), the images as they are.
  void setImageReferencePanel(const std::optional<ImageReferencePanel>& panel);
  // The shown images, with the panel's in place of the one it edits.
  void drawImageReferences();
  std::optional<ImageReferencePanel> m_imageReferencePanel;
  QString m_imageReferencePanelSource; // what its picture was decoded from
  QImage m_imageReferencePanelPicture;

  // Point clouds (mitcad#2240; MainWindowPointClouds.cpp): Insert > Point
  // Cloud, Move Point Cloud, and the shown clouds drawn in the view.
  void registerPointCloudCommands();
  // Move Point Cloud's panel for a cloud: a turn about Z, then distances
  // along the design's axes.
  void movePointCloud(const QString& name) override;
  // After a refresh: the shown clouds' points asked once per change (by
  // their entries in the snapshot) and drawn.
  void followPointClouds();
  // The shown clouds in the view; of the one a shown deviation colours only
  // the points it did not measure, dimmed (mitcad#2265).
  void drawPointClouds();
  QHash<QString, PointCloudDrawn> m_pointCloudPoints; // by name
  QHash<QString, QByteArray> m_pointCloudKeys;        // the entry each was asked for
  // A point cloud tool's panel on a cloud (mitcad#2516): the cloud its
  // Browser row gave, taken by the panel when it starts.
  void startPointCloudTool(const QString& command, const QString& name) override;
  QString m_pointCloudForTool;
  // The cloud a shown Point Cloud Deviation colours and what it measured
  // of it (no cloud: none shown).
  DeviationSample m_deviationSample;
  // Point Cloud Display (mitcad#3533; MainWindowPointCloudDisplay.cpp,
  // view/PointCloudDisplay.hpp): each cloud's point size, colors, opacity
  // and clip for this window's session, never written to the design; its
  // panel opened from the cloud's Browser row, also in a 2D sketch, and
  // the clip turned on or off there.
  void editPointCloudDisplay(const QString& name) override;
  std::optional<bool> pointCloudClipping(const QString& name) const override;
  void setPointCloudClipping(const QString& name, bool on) override;
  PointCloudDisplayLink pointCloudDisplayLink();
  // The cloud's display: the open panel's for its cloud, else the one kept
  // (the defaults when none).
  PointCloudDisplay pointCloudDisplayOf(const QString& name) const;
  // The open 2D sketch's plane where the view shows it (its occurrence's
  // placement included); none outside a 2D sketch.
  std::optional<ClipPlane> pointCloudSketchPlane() const;
  // A cloud as the view draws it with its display: the clip's points, the
  // look; of the deviation's cloud the points it did not measure.
  std::optional<PointCloudDrawn> displayedPointCloud(const QString& name) const;
  // The clouds and a shown deviation's points drawn again after a display
  // changed.
  void redrawPointCloudDisplays();
  // A 2D sketch opened or left: the clouds clipped at its plane follow.
  void followPointCloudSketchPlane();
  // Point Cloud Deviation's points of `cloud` clipped with its clip.
  void clipDeviationOverlay(const QString& cloud, PrintOverlay& drawn) const;
  QHash<QString, PointCloudDisplay> m_pointCloudDisplays; // kept, by cloud name
  std::optional<std::pair<QString, PointCloudDisplay>> m_pointCloudDisplayPanel;
  QString m_pointCloudSketchKey;
  QJsonObject m_printOverlayComputed; // the overlay last shown, as computed
  // Decals (mitcad#2244; MainWindowDecals.cpp): Insert › Decal, a panel
  // that puts an image file on a face and edits one put there.
  void registerDecalCommands();
  CommandDef decalCommand();
  // After a refresh: the shown decals drawn on their faces (their pictures
  // decoded once, by digest).
  void followDecals();
  // A decal's picture, decoded from the design's copy (none when it
  // cannot be).
  QImage decalPicture(const QString& name, const QString& sha256);
  // The decal the Decal panel puts, drawn where its values put it while
  // the panel is open: a new decal's from its file, an edited one's in
  // place of the decal (`editing`: hidden where it was).
  struct DecalPanel {
    DecalShown decal; // `name`: the edited decal's, a new decal's file name
    QString file;     // a new decal's file; empty when editing
    bool editing = false;
  };
  // None: the panel closed (or has no place for it), the decals as they are.
  void setDecalPanel(const std::optional<DecalPanel>& panel);
  // The shown decals, with the panel's in place of the one it edits.
  void drawDecals();
  // The decal under a point of the view's model (a right click on its
  // face, the view's menu: Edit Decal, Hide Decal, Delete Decal); empty
  // when none lies there.
  QString decalUnder(const SelectionItem& picked, const QPoint& globalPosition) const;
  QHash<QString, QImage> m_decalImages; // by digest
  std::optional<DecalPanel> m_decalPanel;
  QString m_decalPanelSource; // what its picture was decoded from
  QImage m_decalPanelPicture;

  // The Center of Mass marker (mitcad#1094; MainWindowCenterOfMass.cpp):
  // Center of Mass in the Inspect group, and after a refresh the marker
  // drawn where the snapshot's `center_of_mass` answer puts it.
  void registerCenterOfMassCommand();
  void followCenterOfMass();
  QString m_loggedCenterOfMass;

  // Comments for AI agents (mitcad#1119; MainWindowComments.cpp): Add
  // Comment and Retarget Comment (a panel that picks the target), View ›
  // Comments… and View › Comment Pins; after a refresh the `comments`
  // query's pins in the view and rows in the Comments panel. The browser's,
  // the timeline's and Edit Parameters' menus add one through
  // addCommentOn (DocumentHost).
  void registerCommentCommands();
  // Add To-do's quick entry (mitcad#8137, view/QuickTodo): Shift+N, the
  // menus and the selection card open one line at the selected thing. Enter
  // adds the to-do and the next click takes the next place, until Esc;
  // More… opens the command's panel with what is written. An agent's
  // ui_command and the chat's picture open the panel (m_todoPanelWanted).
  bool startQuickTodo();
  // Where its line may stand: beside the cards over the view.
  QuickTodoRoom quickTodoRoom() const;
  std::optional<QJsonObject> quickTodoCommand() const;
  void followQuickTodo();
  void addQuickTodo(bool share);
  void openTodoPanel();
  void endQuickTodo();
  // How often an agent used the window's input tools (ui_click, ui_type,
  // ui_dialog, ui_command): what is written meanwhile is not the user's alone.
  int m_agentUiActs = 0;
  int m_quickTodoActs = 0;  // when the entry's text was begun
  int m_todoPanelActs = 0;  // when Add To-do's panel opened; -1: not the user's text
  std::optional<QJsonArray> m_todoPanelReview;

  // The Notebook (mitcad#8137; notebook/MainWindowNotebook.cpp): its page's
  // panel beside the view, what the Browser's rows of it do, its links, its
  // pins and Named Places, files, Search, Export and Import.
  void createNotebook();
  void setPageShown(bool shown);
  // Opens a page ("instructions": the Design Instructions), at a line (from
  // 0); `keyboard`: the page gets it.
  void openPage(const QString& id, int line = -1, bool keyboard = true);
  void followNotebook();
  // What is written on the page saved; false when it cannot be now.
  bool flushNotebook();
  bool notebookUnsaved() const;
  void runNotebookAction(const QString& action, const QString& uid, const QString& component) override;
  void renameNotebookRow(BrowserNode::Type type, const QString& uid, const QString& component);
  PageShown readPage(const QString& id, const QString& text, const QJsonArray& links);
  bool savePage(const QString& id, const QString& text, const QJsonArray& links, const QJsonArray& files,
                bool continues, bool byAgent);
  bool runNotebookCommand(const QJsonObject& command, const QString& what, QJsonObject* answer = nullptr);
  QJsonArray linkItems(const QJsonObject& asked);
  QString pageWhere(const QJsonObject& page) const;
  void pageAction(const QString& action);
  // The pins of the to-dos, the pages and the Named Places in the view.
  void showPins(const QVector<CommentShown>& comments);
  // The name of the page each to-do is on, by the to-do's id.
  QHash<QString, QString> todoPages() const;
  // A page or a Named Place waits for a place in the view: `what` page,
  // place (a new one) or move_place.
  void startNotebookPick(const QString& what, const QString& id);
  bool endNotebookPick();
  bool takeNotebookPick();
  void followNotebookSelection();
  void showNamedPlace(const QString& id);
  void revealLinkTarget(const QJsonObject& target, const QJsonArray& places);
  void openPageLink(const PageLink& link);
  void openLinkTarget(const QJsonObject& target);
  void openAnnotationRow(const QString& name);
  // A to-do's box and its mark in the page's margin.
  void checkTodo(const PageLine& line);
  void sendBackTodo(const QString& id);
  void pinTodo(const PageLine& line, const QJsonObject& link);
  QImage notebookPicture(const QString& name);
  QString freeNotebookFileName(const QString& name) const;
  QByteArray fittedPicture(const QByteArray& bytes, QString& name);
  QByteArray readNotebookFile(const QString& path);
  void openNotebookFile(int number);
  void searchNotebook();
  void exportNotebook();
  void importNotebook(const QString& component);
  void readLinkedNotebook(const QString& component);
  // The assistant (notebook/MainWindowNotebookAssistant.cpp): Plan and Run,
  // and the user's own words approved as they are saved.
  void startPageAssistant(const QString& action, const QString& page);
  bool approveBeforeRun(const QString& action, const QJsonArray& waiting);
  QString pageAssistantReason() const; // why Plan and Run are off; empty: they are not
  void followPageAssistant();
  void shareInstructionsPage();
  QJsonArray agentReviewItems();
  std::optional<QJsonArray> reviewBeforeWriting(bool byAgent);
  void shareWritten(const std::optional<QJsonArray>& before);
  PagePanel* m_page = nullptr;
  QWidget* m_pageContainer = nullptr; // the card, the dock or the window it is in
  QPointer<NotebookSearch> m_notebookSearch;
  QString m_notebookPick; // what waits for a place; empty: nothing
  QString m_notebookPickId;
  QString m_notebookDocument; // the design whose page is open
  QJsonValue m_notebookFiles;
  QHash<QString, QImage> m_notebookPictures; // by name, as long as the files stay
  QHash<QString, QImage> m_linkedPictures;
  QString m_linkedNotebook; // the component whose design's page is read
  std::shared_ptr<QTemporaryDir> m_notebookOpened; // attached files other programs opened
  QuickTodo* m_quickTodo = nullptr;
  QAction* m_quickTodoShare = nullptr;
  bool m_quickTodoOn = false;
  bool m_todoPanelWanted = false;
  QString m_todoPanelText; // More…'s, taken when the panel starts
  // View › Show (mitcad#1287; MainWindowVisibility.cpp): view.show_origins,
  // view.show_construction and view.show_sketches turn a kind of the whole
  // design on or off (the model's set_view_show, display state, in every
  // mode as the light bulbs); their check marks follow the snapshot.
  void registerViewShowCommands();
  // Invert Selection (mitcad#2647; MainWindowInvertSelection.cpp):
  // edit.invert_selection in the Edit menu, the view's context menu and
  // Keyboard Shortcuts; everything shown of the selection's kinds that is
  // not selected, in a command's active input what it takes.
  void registerInvertSelection();
  void invertSelection();
  // Quick selection filters (mitcad#3857, GitHub mitcad/Mitcad#1292;
  // MainWindowSelection.cpp): the SOLID tab's Selection Filters set to
  // every kind (`only` 0: Unrestricted; faces still win over the bodies
  // they lie on) or to the one kind whose row key `only` is, as one
  // change logged "Selection filters: unrestricted" / "Selection filters:
  // only Faces"; a command's own pick filter is not touched. The commands
  // view.selection_filter_unrestricted and view.selection_filter_only_<kind> run it, for
  // keys of the user's own. syncFilterChoices checks Unrestricted and the
  // Only row that match the rows.
  void registerSelectionFilterCommands();
  void chooseIdleFilter(int only);
  void syncFilterChoices();
  // Select Parent and Select Child (mitcad#5212; MainWindowSelectionStep.cpp,
  // framework/SelectionStep.hpp): view.select_parent replaces each selected
  // item with what holds it (a face, edge or vertex its body, a sketch item
  // its sketch, a body or sketch its component occurrence, an occurrence
  // the one it is placed in), view.select_child gives back the selection
  // the last Select Parent replaced. Registered after the quick selection
  // filters (keys of the user's own, the command search), run by
  // Ctrl+Shift+wheel in the 3D view (OcctViewer::setSelectionStepWheel) and
  // by the selection card's arrows (createSelectionStepButtons). Outside
  // commands and sketches only; the selection filters are not touched.
  void registerSelectionStepCommands();
  // The arrows' column right of the card's text, in `place` (column 1 of
  // its row 0); shown while something is selected.
  void createSelectionStepButtons(QGridLayout* place);
  void syncSelectionStepButtons();
  bool selectionStepAvailable() const;
  std::optional<Selection> selectionParents() const;
  // What the rule reads of the design now.
  SelectionStepLookup selectionStepLookup() const;
  // What Alt (the whole body) and Alt+Shift (its component) take in the view
  // now (mitcad#8142, OcctViewer::setWholePick): outside commands and
  // sketches either, whatever the selection filters say; in a command what
  // its active input takes (CommandSession::wholePickOffered); none in a
  // sketch, a plane pick, an annotation's pick, the Render workspace's picks
  // and while a Flex node is pulled.
  WholePick wholePickOffered(WholePick whole) const;
  void selectParent();
  void selectChild();
  SelectionStepStack m_selectionSteps;
  QWidget* m_selectionStepColumn = nullptr;
  QToolButton* m_selectParentButton = nullptr;
  QToolButton* m_selectChildButton = nullptr;
  QString m_loggedSelectionStepButtons; // their state as last logged (UI tests)
  // The Copy and Paste keys of components and bodies (mitcad#6585;
  // MainWindowClipboardKeys.cpp). takesClipboardKeys: they are the design's
  // now (Model mode, the view shown, the keyboard in no other list).
  // clipboardKey: Copy copies the selection when it has a component or a
  // body, Paste pastes into the active component, never Paste New; false
  // when the key is not the design's.
  bool takesClipboardKeys();
  bool clipboardKey(bool paste, bool autoRepeat);
  // The Selection card's settings button (mitcad#6009,
  // MainWindowPanelHelp.cpp): at the right end of the card's heading row,
  // after Select Parent's arrow, while the card shows the selection's
  // lines; opens Preferences on the Selection card page
  // (kSelectionCardSettingsLink). `place` as createSelectionStepButtons'
  // (column 2 of its row 0). Tab reaches it from the 3D view, after the
  // orientation cube's stops (mitcad#6453). Its place and the heading row's
  // buttons are logged for each selection it shows (UI tests).
  void createSelectionCardSettingsButton(QGridLayout* place);
  void syncSelectionCardSettingsButton(bool shown);
  void logSelectionCardTitleRow();
  QWidget* m_selectionCardSettingsColumn = nullptr;
  PreferenceLinkButton* m_selectionCardSettings = nullptr;
  Selection m_selectionCardSettingsOf;   // the selection its place was last logged for
  QString m_loggedSelectionCardSettings; // its place as last logged
  QString m_loggedSelectionCardTitleRow; // the heading row's buttons as last logged
  // View › Full Screen (mitcad#3100, GitHub mitcad/Mitcad#937;
  // MainWindowFullScreen.cpp): view.full_screen puts the design's window
  // into the system's full screen and back (F11 on Windows and Linux,
  // giving way to a key the user bound; macOS keeps its own keys), and its
  // check mark follows the window's state however it changed.
  void registerFullScreenCommand();
  // After the menus: the entry checkable, its mark kept with the window.
  void setUpFullScreenCommand();
  void toggleFullScreen();
  // The components the view shows a body of (their occurrences and the
  // ones above them), the root left out.
  Selection shownComponents() const;
  // What the view shows of `kinds`, picked as `asPicked` says
  // (OcctViewer::shownItems), with the shown components when `kinds` has
  // them.
  Selection shownForInversion(SelectFilter kinds, bool asPicked) const;
  void toggleViewShow(const QString& kind);
  void syncViewShowChecks();
  QString visibilityUnavailable() const;
  // The bodies' look while a 2D sketch is edited changed (mitcad#3236,
  // SketchController::bodyLookChanged, Preferences › Sketch's Fade bodies):
  // the bodies and their section caps shown again, a sketch command's
  // panel told what is shown now, the actions' texts and checks kept.
  void sketchBodyLookChanged();
  // Hide/Show Bodies' text ("Hide Bodies" or "Show Bodies") and Fade
  // Bodies' check as the sketch's choice is now.
  void syncSketchBodyActions();
  // Whether the design's origin is drawn outside Create Sketch's plane
  // pick: View › Show › Origins and the Origin folder's light bulb both on
  // (mitcad#1642), as showDatums draws it.
  bool originsShown() const { return m_snapshot.showOrigins && m_snapshot.originShown; }
  QString m_loggedViewShow; // the last "View Show menu: …" line (UI tests)
  CommandDef commentTargetCommand(bool retarget);
  void followComments();
  void openComments();
  void addCommentOn(const QJsonObject& target, const QString& label, const QString& logged = QString()) override;
  // A comment command, one undo step, as an annotation's
  // (runAnnotationCommand); false with the reason logged when refused.
  // `written`: its text is the user's own alone, shared as it is saved while
  // that preference is on (shareWritten).
  bool runCommentCommand(const QJsonObject& command, const QString& what, bool written = false);
  // A comment's target as a selection; none for a parameter or a free point.
  Selection commentTargetItems(const QJsonObject& target) const;
  // A row of the panel clicked: its target selected and framed.
  void showCommentTarget(const QString& id);
  void retargetComment(const QString& id);
  void setCommentPinsShown(bool shown);
  // Images on comments and replies (mitcad#2011): Capture and Annotate over
  // the view as it is shown, and an image's bytes, read once per file.
  std::optional<CommentImageFile> captureCommentImage(QWidget* parent);
  QByteArray commentImageBytes(const QString& comment, const QString& image);
  // The images Add Comment's panel attaches, cleared when it starts.
  QVector<CommentImageFile> m_commentImages;
  QHash<QString, QByteArray> m_commentImageBytes; // by the file's SHA-256
  QJsonObject m_commentsAnswer; // the `comments` query's, as last read
  QPointer<QDialog> m_commentsWindow;
  QPointer<QWidget> m_commentPins; // view/CommentPinOverlay
  QString m_commentRetarget;       // the comment Retarget Comment pins again
  QString m_loggedComments;
  QString m_loggedCommentsError;

  // The Start tab (mitcad#1258; MainWindowStart.cpp, files/StartPage.hpp):
  // the page over the view while the ribbon's START tab is shown, made when
  // first needed; while it shows, the Floating layout's cards (and the
  // Docked layout's docks and navigation bar, the AppKit frontend's cards)
  // are hidden and come back as they were. A design that opens (or a new
  // one), a command of the 3D view (trigger) and an import leave it for
  // SOLID. A save writes the design's preview (recent::designPreviewPath),
  // which the page's cards and File › Open Recent show; the same picture
  // goes into the design's file for file managers (mitcad#1539,
  // designPreviewPng).
  void createStartPage();
  // Leaving the page logs "Start page left for <tab>" and, once the
  // layouts placed it, "Toolbar panel after the Start page: shown at x,y
  // wxh (<layout>; the window exposed, platform <name>)" or "not shown
  // (<layout>: <why>; ...)" (logToolbarPanelAfterStart, mitcad#2031).
  void updateStartPage(const QString& tab);
  void logToolbarPanelAfterStart();
  bool startPageShown() const;
  void leaveStartPage();
  // What the window shows for the ribbon's tab (its tabChanged): the Start
  // page, the Render workspace, the Make tab's card and markers.
  void ribbonTabShown(const QString& tab);
  // The Start page in step with the tab bar (mitcad#5067): a request for a
  // tab changes the page only through the tab bar's change, so a page that
  // shows while the bar shows another tab already (or is hidden while the
  // bar shows START) would not follow it. After such a request this brings
  // the page to the tab the bar shows; nothing when they agree. Logs
  // "Start page out of step with the tab bar (<tab> shown): brought in step".
  void keepStartPageInStep();
  // The Start tab shown with its page (Home, the page's cards), in step
  // with the tab bar. An open drawing or cut sheet closes first
  // (mitcad#6381): its tab is alone in the bar, without START. False when
  // the drawing stays open (leaveDrawingForStart).
  bool showStartTab();
  // The drawing left for the Start page, before anything on the page
  // changes; true without one, false when the user keeps editing its title
  // block (leaveDrawing, mitcad#6417).
  [[nodiscard]] bool leaveDrawingForStart();
  // The 3D view as a design's preview, 256 px at most a side; null while
  // the view is not shown.
  QImage designPreviewImage() const;
  // Its PNG file; empty for a null image.
  static QByteArray designPreviewPng(const QImage& image);
  // `png`: the image's file, when it was made already.
  void saveDesignPreview(const QString& path, const QImage& image, const QByteArray& png = {});
  // Dropped files, on the window or the Start page: a design opens, the
  // other files come in (an import while no command runs). Design files
  // of other formats dropped on the 3D view of a design with content
  // (`onView`: where, in the view's logical pixels) come in as components
  // without asking, the first at the point of the face under the drop
  // (mitcad#1894).
  void openDropped(const QStringList& paths, std::optional<QPointF> onView = std::nullopt);
  StartPage* m_startPage = nullptr;
  // Linux (mitcad#2031, framework/PaintWatch.hpp): the toolbar panel, the
  // title row, the Start page and the Floating layout's rows and cards
  // logged as painted and presented when the window first shows and when
  // the Start page is left ("Painted: …", "Frame presented with: …",
  // "Paint check …"), so that a session on a desktop that allows no
  // screenshot tells whether they showed. Null elsewhere and in the AppKit
  // frontend.
  void watchOverlayPaints();
  PaintWatch* m_paintWatch = nullptr;
  QStringList m_startHiddenDocks; // the Docked layout's docks it hid
  // Their sizes then, and the window's: given back once the toolbar panel
  // is placed again after the page (restoreStartDockSizes), so a visit to
  // the page leaves the docks as they were. Without it the docks came back
  // before the toolbar panel did and its height was taken from the top
  // one, the Projects panel ~30 px a visit (New Project's add card).
  QHash<QString, QSize> m_startDockSizes;
  QSize m_startWindowSize;
  void restoreStartDockSizes();
  enum class StartToolbar { Whole, TabRow, Hidden };
  StartToolbar m_startToolbar = StartToolbar::Whole; // updateStartToolbar, as logged

  // CAM (mitcad#1013; cam/MainWindowCam.cpp, app/COMMANDS.md "The CNC
  // group"): the Make tab's CNC group. New Setup and the operations'
  // panels (application panels whose OK runs cam_setup_add,
  // cam_operation_add or, opened from a Browser row, their edits), Generate,
  // Simulate, Post Process… and Machines and Tools…; the panels' data on
  // the design (setups, machines with their tools, dialects) and the setup
  // a new operation goes into (the last one added or edited).
  void registerCamCommands();
  // Select Chain (mitcad#3013): whether the right-clicked item is an edge
  // the open Contour panel's Outlines take, and adding the loop of edges
  // round the level face beside it (the `cam_edge_chain` query) to them.
  // Save as Holder… (TL6b): a body saved as a holder of the user's own.
  void saveBodyAsHolder(const QString& body) override;
  // Save as Fixture… (FX2): bodies and placed components as one fixture.
  void saveAsFixture(const Selection& items) override;
  bool camChainOffered(const SelectionItem& item) const;
  void selectCamEdgeChain(const SelectionItem& item);
  // Select Path to Here: the edges from the picked ones to this one too.
  bool camPathOffered(const SelectionItem& item) const;
  void selectCamEdgePath(const SelectionItem& item);
  // Adds the edges `find` gives to a CAM operation's picks; what it
  // refuses in the status bar, a Cancel changes nothing.
  void addCamEdges(const QString& what, const std::function<Selection()>& find);
  // How the operations' panels ask for them (cam/CamEdgeFill.hpp).
  const std::shared_ptr<cam::EdgeFill>& camEdgeFill();
  std::shared_ptr<cam::EdgeFill> m_camEdgeFill;
  CommandDef camSetupCommand();
  CommandDef camOperationCommand(const QString& type);
  CommandDef camAdaptive3dCommand();
  bool acceptCamSetup(const CommandState& state);
  // New Setup's start (mitcad#2805): the default machine for new setups
  // (Machines and Tools…) copied from your library into a design that has
  // no copy of it, its own undo step; what the panel then says when that
  // could not be done (empty: nothing).
  QString addDefaultCamMachine();
  bool acceptCamOperation(const CommandState& state, const QString& type);
  // `also`: the operations computed with it (a V-Carve's clearances and the
  // V-Carve, mitcad#5844), in the setup's order.
  void generateAfterPanel(const CommandState& state, int setup, int operation, const QList<int>& also = {});
  // The V-Carve Clearances of the V-Carve `carve` made to match its panel's
  // Clearance Tools after its add or edit (mitcad#5844), merged with that
  // into one undo step `label` from `depth`; taken back with it when refused.
  bool syncVCarveClearances(const CommandState& state, int setup, int carve, int depth, const QString& label);
  // Router Edge milling (mitcad#2604, step 7, cam/MainWindowCamRouter.cpp):
  // a Router Edge's cut run with its own router bit; the design's Router
  // Edges (uid, name) its panel offers.
  CommandDef camRouterEdgeCommand();
  bool acceptCamRouterEdge(const CommandState& state);
  // Toolpath patterns (PT2, cam/MainWindowCamPattern.cpp).
  CommandDef camPatternCommand();
  bool acceptCamPattern(const CommandState& state);
  // The open panel's pattern as the model places it (mitcad#7227): what
  // `asked` (its setup, place and fields) comes to, its copies and their
  // stock drawn; empty: taken away. Why the model refuses it, in words.
  QString previewCamPattern(const QJsonObject& asked);
  // The patterns' copies of the toolpaths drawn (m_camLines) into
  // m_camCopyLines, the open panel's pattern as previewed; how many copies
  // of operations.
  int placeCamCopies();
  struct CamPatternPreview {
    int setup = 0;
    int index = -1;            // its place in the setup's patterns, -1 for a new one
    QJsonObject row;           // as cam_setups' `patterns` have it, worked out
    bool overlapSaid = false;  // the panel's note says that the copies overlap
  };
  std::optional<CamPatternPreview> m_camPatternPreview;
  // A new pattern's setup and operations for the Pattern panel's init, taken
  // and cleared there: patternCamOperations' or, read by startFeatureCommand
  // before it lets the selection go, camPatternSelection's.
  QJsonObject m_camPatternStart;
  // The same from the CAM operations selected in the Browser (New Pattern
  // on the toolbar); empty when none can go in a new pattern.
  QJsonObject camPatternSelection() const;
  QVector<QPair<QString, QString>> camRouterEdges() const;
  // Nest Parts… and Export Nest PDF… (mitcad#3362, cam/MainWindowCamNest.cpp,
  // app/command-notes/sheet-cutting.md): the parts laid out on stock sheets
  // with a setup per sheet, and the job's PDF with a page per sheet.
  // `edited`: a nest of the `cam_nests` query to nest again (Edit Nest…).
  void registerCamNestCommands();
  void nestParts(const QJsonObject& edited = {});
  // The nest a setup's sheet is of: Edit Nest…, or `again` as it stands.
  void nestPartsOf(int setup, bool again);
  void runNestParts(const QJsonObject& command, int asked);
  void exportNestPdf();
  // Send to a manufacturing service (mitcad#2043,
  // files/MainWindowSendToService.cpp, app/COMMANDS.md "Send to a
  // manufacturing service"): a command per service, which packs the
  // selected bodies (else the only one there is) into a Zip and opens the
  // service's quote page; the design's sheet-metal bodies.
  void registerSendToServiceCommands();
  void sendToService(const ManufacturingService& service);
  // `leftOut`: what the wing left out as its structure's reference says,
  // when nothing was selected (mitcad#7196).
  QStringList bodiesForService(const ManufacturingService& service, QStringList* leftOut) const;
  QStringList sheetBodyUids() const;
  // The parts nested on the sheets of the visible nest setups in the 3D
  // view (mitcad#3698, cam/MainWindowCamNestView.cpp): each copy drawn
  // where its nest places it, picked as its source (an operation's face,
  // edge or point picked on a copy machines every copy of that part on the
  // sheet), and the selected faces and edges of a source highlighted on
  // its copies too.
  struct NestCopyShown {
    QString body;
    QString occurrence;
    QString key; // "1/S01-3": the nest's id and the copy's key
    gp_Trsf placement;
    // Whether the design shows the copy's source body (mitcad#3758): a
    // selected item of a hidden source is highlighted on its copies only.
    bool sourceShown = true;
  };
  std::vector<NestCopyShown> m_nestCopies;
  // The copies as appendNestCopies drew them last, appended again to the
  // bodies a pose shows without the normal refresh (mitcad#3758).
  std::vector<BodyDisplay> m_nestCopyBodies;
  QString m_loggedNestCopies;
  QString m_loggedNestCopyHighlights;
  QString m_loggedPoseNestCopies;
  // Appends to `bodies` (the design's as shown) the copies of the sheets
  // whose setups are visible, in their sources' looks.
  void appendNestCopies(std::vector<BodyDisplay>& bodies);
  // Appends the selection's faces and edges on the shown copies of their
  // bodies, taking no clicks (the copy under them does).
  void addNestCopyHighlights(std::vector<HighlightDisplay>& highlights);
  // Whether `item` (a face, edge or vertex) is of a body the design hides
  // while its nested copies are drawn: highlighted on the copies only
  // (mitcad#3758).
  bool onHiddenNestSource(const SelectionItem& item) const;
  // The copies as last drawn appended to `bodies` (a pose of a joint's
  // drag or animation, a motion study's or an explode view's playback, the
  // pose back after it; mitcad#3758) unless it has them: a nested copy
  // stays on its sheet while its source moves.
  void appendShownNestCopies(std::vector<BodyDisplay>& bodies) const;
  // The design's bodies as the pose after a playback shows them, with the
  // nested copies (mitcad#3758).
  std::vector<BodyDisplay> poseBackBodies();
  // Logs how many of the nested copies `bodies` draws on their sheets
  // (`what`: "a playback frame", "a drag", "the pose back"), when it
  // changes (mitcad#3758).
  void logPoseNestCopies(const std::vector<BodyDisplay>& bodies, const QString& what);
  // Turning on a lathe setup (mitcad#1869, cam/MainWindowCamTurning.cpp).
  void registerCamTurningCommands();
  CommandDef camTurningCommand(const QString& type);
  bool acceptCamTurning(const CommandState& state, const QString& type);
  // A lathe setup's points profiles (rows of points a turning operation
  // may follow in place of the model): new, edited or removed.
  CommandDef camPointsProfileCommand();
  bool acceptCamPointsProfile(const CommandState& state);
  // The contour of the Points Profile panel's rows drawn in the view while
  // it is open (cam_points_path); why there is none, empty when drawn or
  // when there is nothing to draw (no rows yet, the panel ending).
  QString previewCamPointsProfile(const QJsonObject& def);
  // A turning operation's points profile edited from its panel (Geometry's
  // Edit…, mitcad#2767): the operation confirmed as OK does, then Points
  // Profile on the profile, then the operation again.
  void editPointsProfileOf(int setup, int profile);
  // Points Profile on a setup's profile; the operation `reopen` (0: none)
  // opens again for editing when it closes.
  void openPointsProfile(int setup, int profile, int reopen);
  QJsonObject camPanelData() const;
  int camDefaultSetup() const;
  // The Browser's CAM rows (DocumentHost).
  void editCamSetup(int setup) override;
  void editCamOperation(int operation) override;
  void editCamPointsProfile(int setup, int profile) override;
  void runCamAction(const QString& action, int setup) override;
  void postCamOperations(int setup, const QList<int>& operations) override;
  void simulateCamOperations(int setup, const QList<int>& operations, bool raw) override;
  void newCamOperationAfter(int operation, const QString& type) override;
  QVector<CamCommandEntry> camNewOperationCommands(bool turning) const override;
  void newCamOperationIn(int setup, const QString& command) override;
  void copyCamOperations(const QList<int>& operations) override;
  bool hasCamOperationsCopied() const override;
  void pasteCamOperations(int setup, int index) override;
  void copyCamSetup(int setup) override;
  bool hasCamSetupCopied() const override;
  void pasteCamSetup() override;
  void saveCamTemplate(int setup, const QList<int>& operations) override;
  void insertCamTemplate(int setup, int index) override;
  void generateCamOperations(int setup, const QList<int>& operations) override;
  void setCurrentCamOperation(int operation) override;
  void patternCamOperations(int setup, const QList<int>& operations) override;
  void editCamPattern(int setup, int pattern) override;
  // Generate: cam_generate of a setup (0: every one), its result per
  // operation logged ("CAM generate Setup 1: Contour 1 up_to_date, 40
  // moves, …"), failures and the machine check's findings in words.
  // Some operations of a milling setup only (idea C3), with the earlier
  // ones of it they may follow: the model's cam_generate `operations`.
  void generateCam(int setup, const QList<int>& operations = {});
  // The Browser's row of what a job on a setup computes now (m_viewWaitRow):
  // the operation it names, else the setup (0: the first).
  ViewWait::RowOf camRowOf(int setup) const;
  // After each refresh: the states logged ("CAM states: Setup 1: Facing 1
  // up_to_date, …"), the toolpaths drawn again ("CAM toolpaths drawn: …")
  // when the setups or their eyes (the model's `visible`) changed, and
  // drawn (the current operation's highlighted, Simulate's tool).
  void followCam();
  // The shown setups' toolpaths as the last Generate made them (S4b): the
  // lines kept for each operation by the fingerprint Generate recorded
  // (`generated`), up to date drawn, out of date drawn muted (its old
  // toolpath), none kept (an opened file) not drawn. Nothing is computed
  // here except, while Generate asks (m_camComputeSetup), the lines of its
  // up-to-date operations that are not kept or start elsewhere now
  // (cam_toolpaths, cam::keepToolpaths; "CAM moves read of Setup 1: …").
  void updateCamToolpaths();
  // Post Process and Simulate (S4b, user 2026-12-08): the operations they
  // would use (`operations`, else all, with those before them unless
  // `raw`) that are out of date or not generated, named in a question
  // that offers Generate (then true when it brings them up to date) or
  // Cancel (false). True at once when there are none.
  bool camToolpathsReady(const QString& action, int setup, const QList<int>& operations, bool raw);
  // The visible setups' work zeros with the setup panel's (its setup as
  // the panel has it, while it is open) to the view.
  void showCamWorkZeros();
  // The setup panel's work zero for its fields (`cam_setup_work`); empty
  // fields take it away. Why a setup kept with those fields cannot be
  // machined (the work's `error`, not a refusal) goes to
  // m_camPanelSetupProblem, the panel's warning (mitcad#2837).
  void previewCamSetupWorkZero(const QJsonObject& fields);
  void drawCamScene();
  // The operations Simulate plays whose cuts are colored by their feed
  // (Color by Feed, mitcad#8014): none while it is off; and its scale, in
  // the program's units, to the player or Simulate's window.
  QSet<int> camColoredByFeed() const;
  void showCamFeedScale(const cam::FeedScale& scale);
  // A frame of Simulate's player: only what moves with the tool, when the
  // lines are those of the operation it is at (else drawCamScene). The
  // lines of a long program are tens of megabytes to gather and compare.
  void drawCamSceneTool();
  // Simulate's tool, holder and zones into a scene.
  void addCamSceneTool(cam::ToolpathScene& scene) const;
  // The setup the Simulate command plays (mitcad#7376): the design's only
  // one, the one selected in the Browser, else the one chosen in a dialog
  // ("CAM simulate asks which setup: …"); none when that is canceled, 0
  // without setups. A Browser row's menu gives simulateCam its own setup.
  std::optional<int> camSimulateSetup();
  // Simulate: a setup's toolpaths played back in CamSimulateDialog, the
  // tool drawn at the place its slider gives.
  // Simulate of a setup, or of some of its operations (`operations`, from
  // the stock the earlier ones leave or from the raw stock, `raw`). `after`:
  // the operations that cut before those, when they are not the setup's
  // earlier ones (a file of Split output by tool, mitcad#8006).
  void simulateCam(int setup, const QList<int>& operations = {}, bool raw = false,
                   const std::optional<QJsonArray>& after = std::nullopt);
  void camSimulateAt(int index);
  // Simulate of a milling setup (docs/cam.md "Simulation playback";
  // cam/MainWindowCamPlayer.cpp): the player dock under the 3D view
  // (CamPlayerDock) over the setup's timeline (`cam_timeline`), the stock
  // at its time from the model's playback session (`cam_playback`, built
  // after the timeline in one job with Cancel, then only the nodes
  // changed), the tool where the
  // time has it and the readouts ("CAM player: …", "CAM player at …").
  // A lathe setup keeps CamSimulateDialog. `toolpaths`: the setup's
  // `cam_toolpaths`, without its moves.
  void playCam(int setup, const QJsonObject& setupJson, const QJsonObject& toolpaths, const cam::WorkFrame& frame,
               const QList<int>& operations = {}, bool raw = false,
               const std::optional<QJsonArray>& after = std::nullopt);
  void camPlayerAt(double seconds);
  // Stock to Model (S6-3): the comparison's reading where the mouse is on
  // the stock, asked of the model at most every 30 ms (the pointer kept in
  // m_camStockToModelAt meanwhile).
  void camStockToModel();
  // The section (I8, cam/CamSection.hpp): the stock cut where the player's
  // Section row puts the plane, or the cut taken away; the reading at the
  // mouse on the cut face (m_camStockToModelAt, the same 30 ms timer).
  void camSection();
  void camSectionReading();
  // The design's length unit changed while the player is open: its length
  // boxes and the section's reading in the new one (mitcad#6621), and the
  // sentences beside them (mitcad#6636): the stock's words, the problems
  // and the Stock to Model reading, written again from what Simulate last
  // read. The model is not asked: its playback session went with the
  // change, and the next one is a new simulation.
  void followCamPlayerUnit();
  // The problems found, in the design's unit, to the player.
  void showCamPlayerProblems();
  QPointF m_camStockToModelAt;
  QTimer* m_camStockToModelTimer = nullptr;
  // Frames the worst leftover (`gouge` false) or gouge and marks it.
  void camFrameWorst(bool gouge);
  void clearCamPlayer();
  // The window's design replaced (resetCommandState, mitcad#4343): the
  // player and a mill-turn setup's Simulate window closed and their run,
  // stock, tool, machine lines and zones dropped, the uncut stock back;
  // the player is not shown again by a page that hid it. Logged "CAM
  // simulate dropped with its design: player" when there was one.
  void dropCamSimulation();
  struct CamPlayerStock {
    int setup = 0;
    QString name;
    // Some of the setup's operations (none: the whole setup), from the raw
    // stock or from what the earlier ones leave: asked with every request.
    QJsonArray operations;
    bool raw = false;
    std::optional<QJsonArray> after; // see simulateCam
    // The grid asked (Stock Detail when Simulate began, S4c): the same in
    // every request, so the session stays the one built.
    double resolution = 0.0;
    int maxNodes = 150000;
    cam::StockGrid grid;
    // The grid in tiles for drawing: a frame draws again only the tiles
    // its cut touched.
    cam::StockTiling tiling;
    cam::WorkFrame frame;
    quint64 session = 0;
    int moves = 0;
    std::vector<float> heights; // the stock shown
    std::vector<float> part;    // empty: the setup has no bodies
    QJsonObject remaining;
    QHash<int, double> diameters; // by operation id
    // What is drawn of each operation's tool (`cam_tool_bodies`, S4a), by
    // operation id; the solid shown: its operation and Display choices.
    QHash<int, QJsonObject> bodies;
    QString solidKey;
    bool solid = false;
    // The machine's table (`cam_table`, FX1) and whether it is shown.
    QJsonObject table;
    bool tableShown = false;
    // The fixtures (`cam_fixtures`, FX2) and how they are shown: 0 not, 1
    // solid, 2 see-through.
    QJsonObject fixtures;
    int fixturesShown = 0;
    bool shaded = false;
    bool remainingLogged = false;
    // The stock compared with the part (S6): the classes shown (empty: none
    // yet), how the stock is coloured now (0 plain, 1 the material left at
    // the end, 2 compared) and the last report logged.
    std::vector<unsigned char> classes;
    int colouring = 0;
    // The dock says what the colours are (set with the first frame).
    bool described = false;
    QString compareLogged;
    // What the player's sentences were written from, in mm, to write them
    // again in another unit (mitcad#6636): the comparison shown, the last
    // Stock to Model reading (none: it says no length) and the problems as
    // the model words them.
    QJsonObject compare;
    std::optional<QJsonObject> stockToModel;
    std::vector<cam::PlayerProblem> problems;
    // What the all-clear says of a rack changer's own moves (mitcad#6620).
    QString changerSaid;
    // The worst leftover and gouge of the comparison last given (S6-3):
    // design coordinates and value (mm).
    std::optional<std::pair<cam::Point3, double>> worstLeft;
    std::optional<std::pair<cam::Point3, double>> worstGouge;
    // The place last asked of the model (Stock to Model's queries).
    int done = 0;
    double fraction = 0.0;
    // A lathe setup's turned section (two axes for now): the nodes along
    // the work Z and the radii shown; the most left over the part at the
    // end (mm) and whether a tool cuts into it.
    bool turning = false;
    QJsonArray section;
    std::vector<float> inner;
    std::vector<float> outer;
    double turnedLeft = 0.0;
    bool turnedGouged = false;
    // The section shown (I8), and its line last logged.
    cam::StockSection cut;
    bool cutShown = false;
    QString cutLogged;
  };
  std::optional<CamPlayerStock> m_camPlayerStock;
  bool m_camPlayerWaits = false; // its time shown once the model is idle (mitcad#6114)
  QPointer<CamPlayerDock> m_camPlayer;
  // Simulate's stock (mitcad#1013, phase 3; cam/MainWindowCamStock.cpp):
  // cam_simulate read once with snapshots at places along the playback
  // ("CAM stock: …"), the stock as cut drawn at the slider's place
  // (OcctViewer::setCamStock), at the end shaded by the material left over
  // the part, with the material left in words and the legend in the
  // window ("CAM remaining material: …"); cleared when Simulate closes.
  void loadCamStock(int setup, const QString& name, const cam::WorkFrame& frame);
  void showCamStock(int index);
  void clearCamStock();
  QString camRemainingText(const QJsonObject& remaining) const;
  struct CamStockPlayback {
    QString setup;
    cam::StockGrid grid;
    cam::WorkFrame frame;
    std::vector<float> initial;
    std::vector<float> part; // empty: the setup has no bodies
    std::vector<int> places; // each snapshot's place in the playback
    std::vector<QJsonArray> changes;
    QJsonObject remaining;
    std::vector<float> heights; // the snapshot shown
    int shown = -1;             // its index; -1 the stock before the cut
    bool atEnd = false;
    bool remainingLogged = false;
  };
  std::optional<CamStockPlayback> m_camStock;
  // A lathe setup's turned stock is drawn (mitcad#1869), this mesh
  // (mitcad#3629: kept to draw it again when Stock is checked again).
  bool m_camTurnedStock = false;
  cam::StockMesh m_camTurnedMesh;
  // Simulate's Stock check box cleared (mitcad#3629): neither the stock as
  // cut nor the uncut stock drawn until it is checked again or Simulate
  // closes.
  bool m_camStockHidden = false;
  bool camStockHidden() const;
  // The stock as cut at the slider's place to the view (the milling
  // snapshot shown, a lathe's turned stock), nothing while hidden.
  void drawCamStock();
  // Simulate's check boxes to the view: the tool, the holder and spindle,
  // the zones, and the stock with the uncut stock.
  void applyCamSimulateGraphics();
  // A lathe setup's sub-spindle as Simulate draws it (mitcad#2405):
  // cam_simulate's `sub_spindle` with the setup's name and work frame, the
  // lines drawn where it is as the operation at the slider's place cuts
  // ("CAM sub-spindle drawn: …"), cleared with the stock.
  struct CamSubSpindleDrawn {
    QString setup;
    QJsonObject data;
    cam::WorkFrame frame;
  };
  std::optional<CamSubSpindleDrawn> m_camSubSpindle;
  // What Simulate draws of the machine at the slider's place: the holder
  // and the spindle (the sub-spindle, the turret's body, a mill's spindle
  // nose) and apart from them the zones, each shown or hidden by its check
  // box (mitcad#3629).
  std::vector<float> m_camMachineLines;
  std::vector<float> m_camZoneLines;
  // A place Simulate points at (S6-3: the worst leftover or gouge framed).
  std::vector<float> m_camMarkLines;
  QString m_loggedCamSubSpindle;
  void showCamSubSpindle(int operation, const QString& name);
  // A lathe setup's fixed and moving zones and its turret's body as
  // Simulate draws them (mitcad#2412): cam_simulate's `zones` and `turret`
  // per operation with the setup's name and work frame, added to
  // m_camMachineLines after the sub-spindle at the slider's place (the
  // turret round the tool's point in the work coordinates; "CAM zones
  // drawn: …", "CAM turret drawn: …"), cleared with the stock.
  struct CamMachineDrawn {
    QString setup;
    QJsonArray zones;
    QJsonArray turret;
    cam::WorkFrame frame;
  };
  std::optional<CamMachineDrawn> m_camMachineDrawn;
  QString m_loggedCamZones;
  QString m_loggedCamFeeds;
  QString m_loggedCamTurret;
  void showCamMachineParts(int operation, const QString& name, const cam::Point3& tip);
  // Post Process…: the setup, its controller and units asked (its own by
  // default), cam_post written through the save dialog with the dialect's
  // extension ("CAM post written: <path>: grbl, millimetres, 40 lines").
  // With `operations` (an operation's Browser row, mitcad#2806): a program
  // of only those operations of the setup, the setup fixed.
  void postProcessCam(int setup, const QList<int>& operations = {});
  // Split output by tool (mitcad#8006): a program per tool of the setup, as
  // `cam_post_split` plans them, each posted as `asked` (a `cam_post` query
  // without its operations), all checked before the first is written as
  // <name>_<number>_T<tool>.<extension> ("CAM post split written: …").
  void postCamSplit(int setup, const QString& setupName, const QJsonObject& asked);
  void showCamHeldProblem();
  void openCamMachines();
  // Tools › Libraries › Machine Library… (mitcad#2839): Machines and
  // Tools… on your machine library, also with no design open (then, and
  // over a sketch or a command, through a model of its own that holds no
  // design, LibraryItemsHost).
  void openCamMachineLibrary();
  // The Setup and operation panels' library picks (ML3): a library machine
  // copied into the design (its id, empty: none), a standard library's
  // tool into the design's machine `machine` and its crib (its number, 0:
  // none), the Libraries window on the design's machine `machine`.
  QString pickCamLibraryMachine();
  // `diameter` more than 0: only the tools of that diameter (HR1).
  // Make Hole Operations… (HR2): the plan's tools and operations added in
  // one undo step, then generated; `min`, `max` a Drill panel's range.
  void makeHoleOperations(int setup, std::optional<double> min = std::nullopt,
                          std::optional<double> max = std::nullopt);
  // Setup Sheet… (A9; `setup` 0: all setups, SS5): saved as an HTML page
  // and opened to print.
  void saveCamSetupSheet(int setup);
  // The sheet's page (SS5: `setup` 0 the whole job; `current` the setup
  // just posted); empty with `why` when the model makes none, `warning`
  // when pictures were left out. `version`: savedVersion() of the design
  // the sheet is of.
  QString camSheetHtml(int setup, int current, const QJsonObject& version, QString* title, QString& why,
                       QString& warning);
  // The design's version as a sheet names it (mitcad#7224): `{number,
  // date}` of its newest version while the file and the design are that
  // version, the file's `{date}` for one saved without a version, `{}`
  // for a design with changes saved nowhere.
  QJsonObject savedVersion() const;
  // Sanity Check (mitcad#8011, cam/MainWindowCamSanity.cpp): the setup's
  // report shown read-only, with the file posted since compared with the
  // program reviewed before; generates and changes nothing.
  void checkCamSetup(int setup);
  void saveCamSanityCheck(const QString& title, const QString& html, QWidget* parent);
  // The operator pages' words in MitCad's language, for `labels`.
  QJsonObject camPageLabels();
  // What the session keeps of a setup for it: the program last reviewed (the
  // answer's `reviewed`) and the file last posted, apart from the design and
  // its post history.
  struct CamReview {
    QJsonObject reviewed;
    QJsonObject posted; // the query's `posted` without the file's text
    QString path;
  };
  CamReview& camReview(int setup);
  void keepCamPosted(int setup, const QString& path, const QJsonObject& asked, const QJsonObject& posted,
                     int files = 0);
  QHash<int, CamReview> m_camReviews;
  QString m_camReviewsDesign; // m_mcpDocumentId they are of
  // The setups' pictures (setup sheets SS4) put into `html`; the places of
  // those that cannot be made taken out, `why` (in words, lower case) said.
  void fillCamSheetPictures(const QList<int>& setups, QString& html, QString& why);
  int pickCamLibraryTool(const QString& machine, const QString& type, const QString& side, double diameter = 0.0);
  // A Drill panel's suggested tool (HR1): put in while its tool is the
  // suggested one's to choose, and its note row's actions.
  void autoHoleTool(CommandState& state, const CommandContext& context, const QString& type);
  void camHoleToolAction(const QString& action, const QJsonObject& answer, CommandState& state,
                         const CommandContext& context, const QString& type);
  void editCamDesignMachine(const QString& machine);
  // Tool Library… (CNC › Setup, Tools › Libraries): standard tool
  // libraries, tool cribs and the design's copies (CamToolLibraryDialog).
  // Tool Library…; on a design machine (`machine`), its Update from Crib…
  // asked at once with `update` (a setup's Update Tools from Crib…).
  void openCamToolLibrary(const QString& machine = QString(), bool update = false);
  // The Libraries window on its Fixtures tab, to insert one for a setup.
  void openCamFixtureLibrary(int setup);
  // The design's tools whose crib changed (DocumentSnapshot::camCribChanged),
  // read again when the design's machines are not those last read
  // (`force`: a library window closed).
  void readCribChanges(bool force);
  QHash<QString, QList<int>> m_cribChanged;
  QByteArray m_cribChangedFor;
  struct CamLines {
    int setup = 0;
    int operation = 0;
    bool stale = false; // out of date: drawn muted
    cam::PathLines lines;
  };
  struct CamPlaybackOperation {
    int id = 0;
    QString name;
    QString bottomDescription;
    double diameter = 0.0;
    int moves = 0; // source moves (mitcad#3629: a lathe arc is one)
    // Simulate's readouts (mitcad#3629): the work offset (1 for G54), on
    // the sub-spindle, a turning operation (X a diameter, feeds per
    // revolution), the mill's spindle speed or the lathe's `spindle`, the
    // tool's stick-out (0: not known).
    int workOffset = 1;
    bool subSpindle = false;
    bool turning = false;
    double spindleRpm = 0.0;
    QJsonObject latheSpindle;
    double toolLength = 0.0;
  };
  std::vector<CamLines> m_camLines;
  // The toolpath lines Generate made, per operation id, by the fingerprint
  // it recorded (newest first, at most 3: an undo of a Generate draws the
  // one before), each from where the tool was then, so the rapids between
  // operations stay (cam::keepToolpaths).
  cam::KeptToolpaths m_camKeptLines;
  // The setup whose generated toolpaths updateCamToolpaths computes and
  // keeps: 0 every setup, -1 none (only while Generate runs).
  int m_camComputeSetup = -1;
  // updateCamToolpaths runs while Generate asks (Generate draws itself only
  // when its refresh did not).
  int m_camComputeDraws = 0;
  // Whether the hint that Generate draws the toolpaths was given while
  // some are not drawn (said again once all are and some are not again).
  bool m_camUndrawnSaid = false;
  // The Points Profile panel's contour while it is open (previewCamPointsProfile).
  cam::PathLines m_camPointsPreview;
  // The shown lathe setups' shown points profiles, drawn faint
  // (Look::Profile, mitcad#2767; updateCamToolpaths).
  std::vector<float> m_camProfileLines;
  // The toolpath patterns' copies (PT2): their operations' cuts again at
  // each copy but the first, turned with it, and while the Pattern panel is
  // open its copies' stock; drawn faint as the points profiles.
  std::vector<float> m_camCopyLines;
  std::vector<cam::PlaybackPoint> m_camPlayback;
  std::vector<CamPlaybackOperation> m_camPlaybackOperations;
  cam::Point3 m_camPlaybackAxis{0.0, 0.0, 1.0};
  // The playback's setup writes its program in inches; the machine's
  // spindle nose (diameter, length; none: not drawn), mitcad#3629.
  bool m_camPlaybackInches = false;
  std::optional<std::pair<double, double>> m_camSpindleNose;
  std::optional<cam::ToolpathScene::Tool> m_camTool; // Simulate's
  QPointer<CamSimulateDialog> m_camSimulate;
  int m_camCurrentSetup = 0;      // the setup new operations go into
  // The visible setups' work zeros (updateCamToolpaths), the setup panel's
  // setup (0: a new one), whether it is open and its work zero then
  // (mitcad#2762).
  std::vector<cam::WorkZero> m_camWorkZeros;
  int m_camPanelSetup = 0;
  bool m_camPanelOpen = false;
  std::optional<cam::WorkZero> m_camPanelWorkZero;
  QString m_camPanelSetupProblem; // the model's words, untranslated
  int m_camCurrentOperation = 0;  // its Browser row selected, or Simulate's
  int m_camEditedOperation = 0;   // its panel open
  // The two as the view's toolpath lines were last drawn (drawCamScene);
  // none after the lines changed.
  std::optional<std::pair<int, int>> m_camSceneDrawn;
  // New Operation After (idea C9): the operation it follows, its setup, the
  // new one's place there, and the tool, kind and picks it starts from.
  struct CamNextOperation {
    int operation = 0;
    int setup = 0;
    int index = 0;
    int tool = 0;
    QString type;
    QJsonArray inputs;
    QJsonObject depths; // its Top and Bottom go with the picks
  };
  std::optional<CamNextOperation> m_camNextOp;
  int m_camLastTurning = 0;       // the turning operation last added or edited (mitcad#2767)
  // Geometry's Edit… waiting for its operation's OK: the setup and the
  // points profile Points Profile opens on after it (0: none).
  int m_camProfileAfterSetup = 0;
  int m_camProfileAfter = 0;
  QByteArray m_camDrawnKey;       // the setups and eyes the toolpaths were read for
  QString m_loggedCamStates;      // the last "CAM states: …" line
  // Live MCP's input tools (mitcad#1735; MainWindowMcpInput.cpp), only in a
  // run started with --mcp-folder: ui_click and ui_type post mouse and key
  // events to the window as Qt events; ui_dialog opens a window that
  // ui_command refuses (Edit Parameters, Send to Slicer's panel) for
  // viewing, reads its fields and buttons, and closes it.
  QJsonObject mcpClick(const QJsonObject& arguments);
  QJsonObject mcpType(const QJsonObject& arguments);
  QJsonObject mcpDialog(const QJsonObject& arguments);
  // Refuses an input tool outside such a run, in the AppKit window, and
  // while a dialog or a panel opened for viewing is open.
  void mcpRequireInput(bool whileDialog) const;
  // ui_guide (mitcad#2012, tutorials/MainWindowGuide.cpp): a guide step
  // started, ended or read; the result is the guide's state.
  QJsonObject mcpGuide(const QJsonObject& arguments);
  // cloud_publish_suggest (mitcad#2609, MainWindowStart.cpp): the Start
  // page's open publish form filled (this window's, else another's);
  // refused when none is open or the suggestion is.
  QJsonObject mcpPublishSuggest(const QJsonObject& arguments);
  // feedback_refine (mitcad#2626, agent/MainWindowChat.cpp): Send
  // Feedback's open form filled with a refined wish (this window's, else
  // another's); refused when none is open or the fill is.
  QJsonObject mcpFeedbackRefine(const QJsonObject& arguments);
  // The window ui_dialog shows: the one it opened, else the active modal
  // dialog; null when none is open.
  QWidget* mcpShownDialog() const;
  QPointer<QObject> m_mcpDialogWatch;  // mcp::DialogWatch of the last open
  QString m_mcpDialogCommand;          // the command ui_dialog opened
  bool m_mcpDialogQueued = false;      // its action runs right after the call
  // The sketching hint of a new design ("Create a sketch to start
  // modeling…", mitcad#3542; MainWindowStart.cpp): it belongs to the
  // design view, not to the Start page. showSketchHint posts it as
  // showHint does and remembers its text; the page, when it shows, takes
  // it from the Docked status line and the message band (the history
  // keeps it, logged "Sketching hint withdrawn for the Start page"), and
  // leaving the page for the same empty untitled design shows it again
  // ("Sketching hint shown again after the Start page") unless New posted
  // its own or another message shows meanwhile.
  void showSketchHint(const QString& hint);
  void withdrawSketchHintForStartPage();
  void restoreSketchHintAfterStartPage();
  QString m_sketchHint;          // the text of the last one posted
  QString m_sketchHintAtStart;   // the one the Start page took away
public:
  // How large a construction plane or axis is drawn without a size of its
  // own, mm; the design's origin with Size Model's default (mitcad#1748).
  static constexpr double kDefaultDatumSize = 100.0;

private:
  // The design's origin as Preferences › Display › Origin planes says
  // (mitcad#1748, view/OriginPreference.hpp; MainWindowOrigin.cpp): read
  // from the settings, given to the view (OcctViewer::setOriginLook) with
  // the box a fit frames when nothing else is shown (setOriginBox: the
  // planes' box in millimetres with Size Model, the 100 mm centred box
  // with Size Screen, whose planes have no size in the model); with
  // `redraw`, the datums and highlights drawn anew.
  void applyOriginDisplay(bool redraw);
  // The side of the origin planes' squares in their shapes' units: device
  // pixels with Size Screen, millimetres with Size Model.
  double originDrawnSize() const;
  // The same in millimetres of the model as the view shows it now, at the
  // origin drawn at `at` (the active component's, mitcad#3322).
  double originModelSize(const gp_Pnt& at = gp::Origin()) const;
  // The box the origin planes take as the view draws them now, in
  // millimetres: in the positive octant with Style Corner, about the
  // origin with Style Centered.
  Bnd_Box originPlanesBox() const;
  // While Create Sketch waits for a plane in the Floating layout
  // (mitcad#1990): the view moved sideways so that the origin planes are
  // clear of the cards over it (OcctViewer::panClearOfCards, logged "View
  // for the origin planes: moved …"), when its command card or the
  // Browser's card covers part of them; armed as the pick starts and
  // again on each layout of the cards, until the user moves the view.
  void keepOriginClearOfCards();
  // An origin datum's shape as the view draws it (originDatumShape).
  TopoDS_Shape originShape(const QJsonObject& datum) const;
  static SelectKind datumKind(const QString& type);
  void placeDatumDisplay(DatumDisplay& display, const QString& occurrence, bool origin) const;
  // A construction datum's size from the datums query: its
  // `display_size`, else kDefaultDatumSize.
  static double datumDisplaySize(const QJsonObject& datum);
  // Keep Screen Size (mitcad#4634): whether the datums query says a
  // construction plane or axis is drawn at a size on the screen; its shape
  // then, kOriginScreenPixels device pixels across (a square's side, a
  // line's length) about the origin, turned as the occurrence (empty: the
  // root) turns it, and with `anchor` where it is drawn in the design (the
  // middle of its drawn extent, placed by the occurrence); and a display
  // drawn so (its shape, its screenAnchor and keepScreenSize).
  static bool keepsScreenSize(const QJsonObject& datum);
  TopoDS_Shape screenDatumShape(const QJsonObject& datum, const QString& occurrence, gp_Pnt* anchor) const;
  void placeScreenDatum(DatumDisplay& display, const QJsonObject& datum, const QString& occurrence) const;
  // The resize handles of the one selected construction plane or axis,
  // while no command or sketch runs and the design may be changed; hidden
  // otherwise (view/DatumHandles.hpp). They sit where it is drawn (its
  // `drawn` extent, mitcad#1827); their menu's Reset Size and Position
  // clears its size and its shift (mitcad#8084).
  void updateDatumHandles();
  // For UI tests (mitcad#1827): "Datum <uid> drawn <w> x <h> mm (<source>)"
  // of a construction plane, "Datum <uid> drawn <l> mm long (<source>)" of
  // an axis, when it changes.
  void logDrawnDatum(const QString& uid, const QJsonObject& datum);
  OriginDisplay m_originDisplay;
  QPointer<DatumHandles> m_datumHandles;
  // The normal of a finished construction plane (mitcad#6564, GitHub
  // mitcad/Mitcad#1910): of the one selected and of the one under the
  // pointer in the view or in the Browser, while no command or sketch runs
  // and the plane is shown where it is pointed at
  // (view/PlaneNormalMarkers.hpp). viewHoveredPlane follows the view's
  // hover; the datums are the ones showDatums read last, so that a hover
  // asks the model nothing.
  void updatePlaneNormals();
  void viewHoveredPlane(const SelectionItem& item);
  QPointer<PlaneNormalMarkers> m_planeNormals;
  SelectionItem m_viewPlaneHover; // an invalid item: none
  // Forms (mitcad#1757; MainWindowForm.cpp): Edit Form registered with its
  // hooks, opened for a Form feature (editFeature), its cage drawn and
  // picked over the view while it is open, and where the Form's component
  // is seen (none: the root's).
  void registerFormCommands();
  // Whether Edit Form is open; Fill Hole and Bridge (mitcad#1941) choose
  // their edit (`action`) in it and apply it.
  bool formEditOpen() const;
  void applyFormEdit(const QString& action);
  void editForm(const QString& uid);
  void endFormEdit();
  std::optional<gp_Trsf> formPlacement() const;
  bool hasKeptCage(const QString& body) const override;
  void openKeptCage(const QString& body) override;
  QString m_formEditUid;
  QPointer<FormCageOverlay> m_formOverlay;
  // Edit Form's Display (mitcad#5525): Box leaves the edited Form's bodies
  // out of the view (displayBodies; m_formBodiesLeftOut, the Form's uid,
  // empty while none are) and draws the cage as shaded faces; Smooth and
  // the panel's end draw them again. No light bulb changes.
  void setFormBoxDisplay(bool box);
  QString m_formBodiesLeftOut;
  QHash<QString, QString> m_loggedDrawn;
  // The Render workspace (mitcad#2013; MainWindowRender.cpp): made with
  // the ribbon (its stages are the Render tab's page), its panels placed as
  // cards (Floating) or docks (Docked), shown while the Render tab is: the
  // other cards and docks hidden meanwhile and back as they were after.
  void createRenderWorkspace();
  void addRenderPanels();
  void updateRenderWorkspace(const QString& tab);
  // The design's render settings and shots changed (after each change of
  // the model).
  void refreshRenderWorkspace();
  RenderWorkspace* m_renderWorkspace = nullptr;
  QList<GlassCard*> m_renderCards;
  QList<QDockWidget*> m_renderDocks;
  QStringList m_renderHiddenDocks; // the Docked layout's docks it hid
  // The Docked layout's Render docks in the places of the docks they hide,
  // and those docks back at their sizes after (mitcad#2077; conventions 15
  // and 18): each hidden dock's size by its name, and in each dock area
  // the first hidden dock's name and size. Logged once laid out as "Render
  // docks in the places of the docks they hide: renderLeftPanel 240
  // (browserDock 240), …" and "Docks given back at their sizes:
  // browserDock 240, …" ("… not in the places …", "… not given back …"
  // with the sizes when one is off by more than a pixel).
  struct HiddenDockPlace {
    QString name;
    QSize size;
  };
  void placeRenderDocks();
  void giveBackRenderDockSizes();
  void logRenderDockPlaces(bool open);
  QHash<QString, QSize> m_renderHiddenSizes;
  QHash<int, HiddenDockPlace> m_renderAreaPlaces; // by Qt::DockWidgetArea

  // The kept arrangement of the docks (mitcad#2070, MainWindowDocks.cpp):
  // whether this window has one (the Docked layout's Qt window), the docks
  // left out of it (the Render workspace's), the default arrangement taken
  // right after the docks were made, and the visibility that follows other
  // state (the Configuration dock the design's options, the Projects dock
  // View › Projects, View › Chat the Chat dock) applied after a restore.
  bool keepsDockArrangement() const;
  QStringList dockArrangementLeftOut() const;
  void captureDefaultDocks();
  void applyFollowedDockVisibility();
  // The docks hidden only by the Start page, the Render workspace or a
  // drawing: kept as shown (mitcad#3258 shares it with the export).
  QStringList docksShownOutside() const;
  QByteArray m_defaultDockState;
  QHash<QString, Qt::DockWidgetArea> m_defaultDockAreas;
  // A kept arrangement was restored: the start-up widths of the Command and
  // Projects docks (their own keys) are not applied over it.
  bool m_dockStateRestored = false;
  // `kept` given to the docks (restoreDockState) with the Projects panel's
  // own choice kept and the followed visibility applied after it, the docks
  // Qt left elsewhere moved to their areas once shown; logs "<label>
  // restored: ..." or "<label> ignored: ...; the default arrangement".
  bool applyKeptDocks(const KeptDockState& kept, bool keepFloating, const QString& label);
  // After the docks were arranged while a page is in front: the Start page,
  // the Render workspace or a drawing hides again the docks it keeps
  // hidden (as Restore Default Layout leaves them, mitcad#2070).
  void hideDocksBehindPage(const QList<QDockWidget*>& docks);

  // Panel layouts and design tags (mitcad#3634, MainWindowPanelLayouts.cpp).
  // A design opened, made or recovered in the window (installDocument,
  // `previous` the path of the design before): its own arrangement where
  // one is kept, else the default panel layout (not again in a new window
  // that took it already), and its tab color override. Nothing for the
  // same file read again, nor under the Start page.
  void designPanelLayoutOpened(const QString& previous);
  // The design's page shown or not (setDocumentVisible: another tab
  // chosen): its floating docks hidden with it at their frames, and shown
  // again there ("Floating panels hidden with their design: ...", "...
  // shown with their design: ...").
  void setPagePanelsShown(bool shown);
  // Its modeless windows the same way (mitcad#6691,
  // framework/DesignWindows.hpp; ViewerVisibility.cpp), in every layout:
  // those open hidden with the page and shown again at their places
  // ("Windows hidden with their design: parameters (Bracket)", "... shown
  // with their design: ..."). With the Parameters window open, the design
  // shown instead opens its own (WindowManager::parametersLeft,
  // showParametersInPlace), without taking the keyboard.
  // One the user keeps visible (Keep visible in the Parameters window,
  // mitcad#8100) stays until that is cleared (hidePageWindows again).
  void setPageWindowsShown(bool shown);
  void hidePageWindows();
  void showParametersInPlace();
  bool m_pageWindowsShown = true;
  int m_pageWindowsTurn = 0; // counts its changes
  DesignWindows m_designWindows;
  // A dock shown or hidden by the window, not by the user: its View ›
  // Panels entry's handlers (View › Projects remembered) do not run.
  static void setDockShownQuietly(QDockWidget* dock, bool shown);
  int m_designTag = -1;
  QColor m_designTagOverride;
  QString m_loggedDesignCue;
  // The design's name the cue last showed: updateWindowTitle refreshes the
  // cue when the name changes (Save As, mitcad#4330).
  QString m_designCueShownName;
  bool m_pagePanelsShown = true;
  QStringList m_pageHiddenDocks;          // floating docks hidden with the page
  QHash<QString, QRect> m_pageHiddenFrames; // and where they were
  QStringList m_coveredDocks;             // under the active design's floating docks
  QHash<QString, QRect> m_coveredFrames;
  // The default panel layout was given to this new window: the design that
  // first comes to it takes no default again (its own arrangement it does).
  bool m_freshPanelLayout = false;

  // A drawing in the Docked layout (mitcad#2082, MainWindowDocks.cpp): the
  // sheet takes the view as the Floating layout's does, so the model's
  // docks shown (Command, Timeline, Projects, Configuration) are hidden
  // while it is open and shown again when it closes; the Browser and the
  // Chat panel stay. A dock the user had hidden stays hidden. Logs "Drawing
  // docks hidden: commandDock, timelineDock" and "Drawing docks shown
  // again: ...".
  static QStringList drawingHiddenDockNames();
  void updateDrawingDocks(bool open);
  // Docks a page hid (the Start page, the Render workspace, a drawing)
  // shown again as it closes; one another page still keeps hidden (the
  // Start page shown, Render open, a drawing open for the model's docks)
  // goes to that page's list instead, so that the pages never show a dock
  // the other hid.
  // A floating dock of a design whose tab is not shown goes to
  // m_pageHiddenDocks, one under the active design's floating docks stays
  // in m_coveredDocks (mitcad#4494).
  void showDocksAgain(const QStringList& names);
  // A dock hidden for good (its View › Panels entry off) taken off every
  // list above, so that nothing shows it again (mitcad#4494).
  void keepDockHidden(const QString& name);
  QStringList m_drawingHiddenDocks; // the docks a drawing hid
  bool m_drawingDocksHidden = false; // a drawing holds the model's docks hidden

  // Scripts and macros (mitcad#2245, files/MainWindowScripts.cpp, app/COMMANDS.md
  // "Macros and scripts"): File › Export Timeline as Script…, Tools › Macro ›
  // Record Macro, Stop Recording, Save Macro… and Run Script…; the
  // recording indicator (the project indicator's neighbour: the top bar of
  // Windows and Linux, the Docked status bar of macOS), which stops the
  // recording when clicked.
  void registerScriptCommands();
  void createMacroIndicator();
  void exportTimelineScript();
  void startMacroRecording();
  void stopMacroRecording();
  void saveMacro();
  void runScriptFile();
  void updateMacroIndicator();
  QToolButton* m_macroIndicator = nullptr;

  // The Favorite Parameters panel (mitcad#2203, GitHub mitcad/Mitcad#547;
  // browser/MainWindowFavoriteParameters.cpp): manage.favorite_parameters
  // shows or hides it, its × hides it; the choice is kept per user. A card
  // in the left column between the Configuration card and the browser's
  // (Floating), or a dock of its own above the browser's (Docked).
  void registerFavoriteParametersCommands();
  void addFavoriteParametersCard();
  void dockFavoriteParametersPanel(QDockWidget* browserDock);
  void setFavoriteParametersShown(bool shown);
  static bool favoriteParametersShownAtStart();
  void followFavoriteParametersAction(bool shown);
  // One card, not two (mitcad#2691, the owner 29.11.2026): while the
  // Configuration panel shows the design's form (ConfigurationBar::
  // formShownChanged), the panel is hidden whatever the user's choice,
  // which comes back with it (applyFavoriteParametersShown).
  void followConfigurationForm(bool shown);
  void applyFavoriteParametersShown();
  QPointer<QWidget> m_favoriteParametersContainer;
  bool m_favoriteParametersShown = false;
  bool m_configurationShowsForm = false;

  // Exploded views (mitcad#2113; MainWindowExplode.cpp): Explode (the
  // Assemble group) opens the Explode panel (motion/ExplodeViewDialog),
  // whose steps Explode Step makes and edits; a view shown exploded in the
  // 3D view (the Browser's Exploded Views rows) at a time of its animation
  // (none: every step done), with its trail lines. Commands work on the
  // design assembled: showBodies shows it exploded again after them.
  void registerExplodeCommands();
  void openExplodeView(const QString& name) override;
  void showExplodeView(const QString& name) override;
  QString shownExplodeView() const override { return m_explodeShown; }
  // The view and time the 3D view shows the bodies by now (mitcad#2328):
  // when idle, and while a command that keeps it runs (Measure,
  // CommandDef::keepsExplode); empty otherwise.
  QJsonObject shownExplode() const override;
  bool explodeDisplayed() const;
  // The shown view at a time of its animation (the panel's playback).
  void showExplodeAt(const QString& name, std::optional<double> time);
  // Explode Step's panel for a step of a view (-1: a new one).
  void editExplodeStep(const QString& view, int step);
  // The bodies at the shown view's places (none shown: as they are) and
  // its trail lines in the view; a view that is gone is shown no more.
  void explodeBodies(std::vector<BodyDisplay>& bodies);
  // After a refresh (a step made, Undo, any change): the open Explode
  // panel reads the views again (not while it plays).
  void followExplodePanel();
  QPointer<QDialog> m_explodeDialog;
  QString m_explodeShown;
  std::optional<double> m_explodeTime;
  QString m_loggedExplode;
  // The command the shown explode was last logged as kept for (UI tests).
  QString m_loggedExplodeKept;

  // View › Toolbar Panel (mitcad#2426, GitHub mitcad/Mitcad#571;
  // MainWindowToolbarPanel.cpp): the toolbar panel hidden in every window
  // and design by one setting (view/toolbarPanelHidden, kept between
  // starts), shown for a while by a rest of the pointer at the view's top
  // edge (ToolbarPanelReveal). The Start page hides it as before; leaving
  // the page gives the user's state back.
  void registerToolbarPanelCommands();
  // After the panels: the entry's check mark, the reveal, the kept state.
  void setUpToolbarPanelHiding();
  // The setting for every window, logged and said once (the way back).
  void setToolbarPanelHiddenEverywhere(bool hidden);
  // The setting applied to this window: its panel hidden or shown, the
  // reveal's band, the entry's check mark.
  void applyToolbarPanelHidden();
  bool toolbarPanelRevealed() const;
  // The panel shown over the view and back (the reveal's hooks), and the
  // band's place in its parent (none while the panel shows or over the
  // Start page).
  void revealToolbarPanel();
  void concealToolbarPanel(const QString& how);
  QRect toolbarPanelBand() const;
  // The widget that shows: the Floating layout's panel row (the ribbon),
  // the Docked layout's panel; null without either (the AppKit frontend,
  // the macOS Docked toolbar of MITCAD_MAC_UI).
  QWidget* toolbarPanelWidget() const;
  // A command's panel opened (startFeatureCommand): started from the
  // revealed toolbar panel, the panel stays until the command ends
  // (mitcad#2472, ToolbarPanelReveal::keepFor).
  void keepToolbarPanelFor(CommandSession& session);
  ToolbarPanelReveal* m_toolbarPanelReveal = nullptr;
  // Kept for a command's panel, the revealed panel takes its room as when
  // shown (keepToolbarPanelFor) until it goes (concealToolbarPanel).
  bool m_toolbarPanelRoom = false;
  bool m_toolbarPanelHidden = false;

  // View › Panels › Timeline and Timeline in Separate Window (mitcad#3663,
  // GitHub mitcad/Mitcad#1238; browser/MainWindowTimelinePanel.cpp): the
  // Timeline hidden in every window by one setting (view/timelineHidden,
  // Alt+Shift+T, kept between starts), its strip shown for a while by a
  // rest of the pointer at the view's bottom edge (ToolbarPanelReveal), and
  // in a window of its own (Docked: its dock floated as a system window;
  // Floating: a TimelineWindow, its place kept).
  void registerTimelinePanelCommands();
  // After the panels: the entries in View › Panels, the edge, the drag out
  // of the Floating strip, the kept state.
  void setUpTimelinePanel();
  void setTimelineHiddenEverywhere(bool hidden);
  // The setting applied to this window: the panel hidden or shown (a page
  // that hides the docks keeps it hidden until it closes), the Timeline's
  // own window shown with this window, the band, the check marks.
  void applyTimelineHidden();
  // View › Panels › Timeline's check mark: on while the setting shows the
  // Timeline and the system has not minimized its window (mitcad#4555).
  void updateTimelineEntry();
  // Hidden as the strip at the bottom with a design shown: the edge shows
  // it.
  bool timelineRevealable() const;
  bool timelineRevealed() const;
  QRect timelineBand() const;
  // The widget that shows over the view while revealed: the Floating card,
  // the Docked holder of the timeline's place.
  QWidget* timelinePanelWidget() const;
  void revealTimeline();
  void concealTimeline(const QString& how);
  void placeTimelineRevealHolder();
  // A command's panel opened (startFeatureCommand): started from the
  // revealed strip, it stays until the command ends.
  void keepTimelineFor(CommandSession& session);
  // In a window of its own or back; `grab`: dragged out by its edge at this
  // global point (the window under the pointer, its move left to the
  // system).
  void setTimelineDetached(bool detached, const QPoint& grab = QPoint());
  bool timelineDetached() const;
  void saveTimelineWindowPlace() const;
  ToolbarPanelReveal* m_timelineReveal = nullptr;
  bool m_timelineHidden = false;
  bool m_timelinePanelReady = false;
  bool m_timelineDetached = false; // Floating: in its TimelineWindow
  QPointer<TimelineWindow> m_timelineWindow;
  QPointer<QWidget> m_timelineRevealHolder; // Docked: over the view while revealed
  int m_timelineDockHeight = 0;             // Docked: the dock's height when it was hidden

  // The timeline's History list (mitcad#2427, GitHub mitcad/Mitcad#581;
  // browser/MainWindowTimelineList.cpp): Preferences › Display › Timeline
  // shows the timeline as the bottom strip or as the History list in the
  // left column under the Browser, its panel moved there: the same
  // "timelineDock" dock split under the Browser's (Docked) or card stacked
  // under the Browser's in the left column (Floating), with the sketch's
  // items in its place while a sketch is edited. Followed at once, logged
  // "Timeline panel: history list under the Browser" or "Timeline panel:
  // strip at the bottom".
  void followTimelinePresentation();
  void applyTimelinePresentation();
  // A card of the Floating layout collapsed as the user left it
  // (mitcad#6572): collapsed when the setting says so, and the setting
  // following the user's changes from now on.
  void restoreCardCollapsed(GlassCard* card, const char* key, const QString& name);
  void keepCardCollapsed(GlassCard* card, const char* key, const QString& name);
  // The Floating card's content height for its page in sight.
  int timelineCardContentHeight() const;
  QPointer<GlassCard> m_timelineCard; // Floating
  QString m_loggedTimelinePanel;

  // Construction sets (mitcad#2514, GitHub mitcad/Mitcad#656;
  // MainWindowConstructionSets.cpp): New Construction Set and Deactivate
  // Construction Set in the Surface tab's Construct group, which the
  // BrowserController carries out as its Browser rows do.
  void registerConstructionSetCommands();

  // The Simulate workspace (mitcad#1335, its tabs the study types since
  // mitcad#5712; simulate/MainWindowSimulate.cpp,
  // app/COMMANDS.md "The Simulate workspace"): New Study and Edit Study, Study
  // Material, the supports' and loads' panels (application panels whose OK
  // runs add_simulation_study or edit_simulation_study), Mesh Settings,
  // Check, Solve (with the results cache), Results (colour contours from
  // simulation_field, the legend in its panel), Hide Results and Export
  // VTK…; the Browser's Simulation Studies rows (DocumentHost).
  void registerSimulateCommands();
  CommandDef simulationStudyCommand();
  CommandDef simulationMaterialCommand();
  CommandDef simulationItemCommand(const QString& type);
  // Fixed started by its key outside Simulate (CommandDef::placeForKey,
  // mitcad#7828): the study's tab shown, the study current. With that tab
  // hidden the command starts where the user is; false when it would then be
  // for another study.
  bool showStudyForKey(const QString& study);
  CommandDef simulationMeshCommand();
  CommandDef simulationResultsCommand();
  // A thermal study's conditions (mitcad#3277,
  // simulate/MainWindowSimulateThermal.cpp): Temperature, Convection, Heat
  // Flux, Heat Generation and Radiation.
  void registerSimulateThermalCommands();
  CommandDef simulationThermalCommand(const QString& type);
  // Contacts that open and slide and bolt preload (mitcad#3278,
  // simulate/MainWindowSimulateContacts.cpp): the Contact and Bolt Preload
  // panels.
  void registerSimulateContactCommands();
  CommandDef simulationContactCommand();
  CommandDef simulationBoltCommand();
  // Beams and shells (mitcad#3280, simulate/MainWindowSimulateBeams.cpp):
  // the Beam or Shell panel.
  void registerSimulateBeamCommands();
  CommandDef simulationIdealisationCommand();
  // A beam's or a shell's Browser row (mitcad#4809): Beam or Shell on the
  // body, or the body a solid again.
  void runSimulationMemberAction(const QString& action, const QJsonObject& study, const QString& body);
  // The study the Simulate workspace works on: the last one added, edited
  // or picked, else the design's last; on a study type's tab (mitcad#5712)
  // only a study of that type, the last one added, edited or picked, else
  // the design's last of it; empty without one.
  QString simulationStudy() const;
  // The current study set (added, edited, picked): in the Simulate
  // workspace its type's tab shown (mitcad#5712: a study's own tab is the
  // one of its type); `kind` its type when the snapshot may not have it yet.
  void setSimulationStudy(const QString& study, const QString& kind = QString());
  // Whether the Simulate workspace is shown (mitcad#5712), and the study
  // type of its tab shown ("thermal_stress"), empty on any other tab.
  bool simulateWorkspaceShown() const;
  QString simulationTabKind() const;
  // Where solved results are cached: the project's .mitcad/cache/simulation,
  // else the user's cache folder.
  QString simulationCacheFolder() const;
  // `loadCase`: a new load's Load Case choice (simulationLoadCaseInput), the
  // cases written in the same edit; empty: the cases follow by themselves.
  bool putSimulationItem(const QString& study, const QString& list, const QString& replaced,
                         const QJsonObject& item, const QString& loadCase = QString());
  QString simulationItemName(const QString& study, const QString& stem) const;
  // The Name row of a support's, a load's or a thermal condition's panel:
  // while it is empty it shows the name OK gives (mitcad#6728),
  // simulationDefaultName: the edited one's own, else the stem's next one.
  InputDef simulationNameInput(const QString& stem);
  QString simulationDefaultName(const CommandState& state, const QString& stem) const;
  // A panel's support or load as OK puts it into its study, and drawn before
  // that (mitcad#6728, simulate/MainWindowSimulateGlyphs.cpp): the `study`,
  // the `list`, the `name` and the `item` with it, and the one it `replaces`
  // when there is one. previewSimulationItem, the panels' acceptPreview,
  // draws the study's glyphs with it; an empty definition draws the
  // study's own again. acceptSimulationItem puts it into the study.
  QJsonObject simulationItemDraft(const CommandState& state, bool support, const QString& stem, QJsonObject item) const;
  QString previewSimulationItem(const QJsonObject& draft);
  bool acceptSimulationItem(const CommandState& state, const QJsonObject& draft);
  QJsonObject m_simulationItemPreview;
  // The simulation_field query's answer drawn; why not, empty when drawn.
  // `moving`: an animation is about to draw its first picture in its place,
  // so that the still one never shows (mitcad#6728).
  QString showSimulationField(QJsonObject field, bool moving = false);
  // The same answer as the view would draw it, with the legend's range, bands
  // and names, but not shown; empty with `why` when there is none. `current`:
  // whether the results are of the design as it is.
  simulate::ResultsMesh simulationFieldMesh(QJsonObject field, QString& why, bool* current = nullptr);
  // The simulation_path_curve answer of such a picture with a `path`
  // (mitcad#8145, app/command-notes/simulate-airflow-curves.md), its points on
  // the shape drawn at `scale`: {} without a path or where the quantity has no
  // values along one, and {"refused": why} in words where the model gives none.
  // simulationPathChart is its chart, in the result's name and unit.
  QJsonObject simulationPathCurve(const QJsonObject& field, std::optional<double> scale) const;
  simulate::ResultCurve simulationPathChart(const QJsonObject& answer) const;
  QJsonObject m_simulationPath; // of the picture simulationFieldMesh made last
  // What the view reads under the pointer (mitcad#8205,
  // simulate/MainWindowSimulateReading.cpp): the nodes of the element a triangle
  // of the results is of; none while a job has the design.
  void setUpSimulationReading();
  std::shared_ptr<const simulate::ElementReading> simulationElementReading(const simulate::ResultsMesh& mesh,
                                                                           int triangle) const;
  // The simulation_field request of the results in the view (mitcad#6974);
  // empty while they are a picture of another kind (Show Mesh, a flow
  // study's). The view's context menu turns the mesh's edges on and off with
  // it, as Results' Mesh Edges does.
  QJsonObject m_simulationShownField;
  bool simulationMeshEdgesOffered() const;
  bool simulationMeshEdgesShown() const;
  // Mesh Edges ("mesh_edges") or Supports and Loads ("glyphs") of the results
  // in the view on or off, kept with the study's display.
  void toggleSimulationOverlay(const QString& what);
  // Show Results / Hide Results, Mesh Edges and Supports and Loads in the
  // view's context menu, those that can run while no command does.
  void addSimulationResultEntries(QMenu& menu, QStringList& entries);
  // Results' Palette row (mitcad#6728), of every study's bodies colored by a
  // result, and the color bar's Orientation (mitcad#7830), of Results and Add
  // View to Report.
  InputDef simulationColorScaleInput();
  InputDef simulationBarOrientationInput();
  void exportSimulationVtk(const QString& study);
  void runSimulationAction(const QString& action, const QString& study, const QString& kind = QString(),
                           const QString& item = QString()) override;
  QString simulationCancelName(const QString& study) const override; // mitcad#6426
  // The axis of a pick (the measure query's), and a panel's put into its
  // item with the geometry it follows: the one picked, else the edited
  // item's, else its first round face's; false when none has one.
  QJsonObject itemAxis(const SelectionItem& item) const;
  bool putSimulationAxis(const CommandState& state, QJsonObject& item) const;
  // Solve: prepared on this thread (the check, the cache, the shapes'
  // copies), run on a worker thread with its stage in the status line ("Simulation
  // solve Simulation1 progress: assembly") and Cancel Solve; one at a time.
  void solveSimulationInBackground(const QString& study);
  struct SimulationSolveRun;
  std::shared_ptr<SimulationSolveRun> m_simulationSolve;
  // The study it solves; empty when none runs, and while its study is deleted
  // (mitcad#7414).
  QString m_simulationSolveStudy;
  // What a worker's study is (simulate/MainWindowSimulateStudies.cpp): its
  // name last, and its identity, which finds it under another name and
  // after Undo.
  struct SimulationWorkOf {
    QString name;
    qint64 identity = 0;
  };
  SimulationWorkOf m_simulationSolveOf;
  SimulationWorkOf m_simulationMeshOf;
  SimulationWorkOf m_flowRangeOf;
  // A study's `identity` in the snapshot; 0 when there is none of the name.
  qint64 simulationIdentity(const QString& study) const;
  // A worker's study for the user: `study` (one of the three), or
  // "Static1 (deleted)" while it is empty.
  QString simulationWorkName(const QString& study, const SimulationWorkOf& work) const;
  // Said at the end of work whose study is deleted.
  QString simulationGoneText(const QString& study) const;
  // After every change of the design: what is kept by a study's name goes
  // with the study, and the running work's study is found again.
  void followSimulationStudies();
  void setSimulationStudyAside(const QString& study, qint64 identity);
  void takeSimulationStudyBack(const QString& study, qint64 identity);
  // Stopping it where the user sees it (mitcad#6426,
  // MainWindowSimulateCancel.cpp): the solve, the meshing or the parameter
  // range that runs, whichever study's tab or workspace is shown. Its
  // progress has Cancel beside it (showSimulationProgress); the cancel says
  // "Canceling …" at once and keeps Cancel Solve disabled until the worker
  // has stopped (m_simulation*Canceling); closing the design or MitCad
  // stops it and waits for it no longer than it takes to stop
  // (stopSimulationWork).
  // Which work a Cancel stops: the solve and the meshing (Cancel Solve),
  // the parameter range (Cancel Range), or all of it (closing).
  enum class SimulationWork { Solve, Range, All };
  void cancelSimulationWork(SimulationWork work);
  // The progress line of `work`, with Cancel beside it; while that work is
  // being stopped, its "Canceling …" instead.
  void showSimulationProgress(const QString& text, SimulationWork work);
  QString simulationCancelingText(SimulationWork work) const;
  // The study whose work runs: the solve's, the meshing's, the range's;
  // empty when none runs. Its kind of work in words for Solve's tooltip.
  QString simulationWorkStudy() const;
  QString simulationWorkText() const;
  // A solve stopped without results of its own: what is kept, in words.
  QString simulationCanceledText(const QString& study);
  // Closing the design or MitCad: every simulation worker stopped and
  // waited for; false when one did not stop in time (it then ends alone).
  // `settle`: their ends handled at once (not while the window goes).
  bool stopSimulationWork(const char* why, bool settle = true);
  // The work that did not stop in time is no longer the window's: another
  // design can be solved, and its late end changes nothing here.
  void detachSimulationWork();
  void keepSimulationThread(QThread* thread);
  bool cancelSimulationSolve(); // MainWindowSimulate.cpp
  bool stopFlowRange();         // FlowStudyCompare.cpp, nothing shown
  bool m_simulationSolveCanceling = false;
  bool m_simulationMeshCanceling = false;
  bool m_flowRangeCanceling = false;
  QString m_simulationSolveStage; // its stage shown last ("factorisation")
  // The study being meshed, and the one whose range is solved; as
  // m_simulationSolveStudy.
  QString m_simulationMeshStudy;
  QString m_flowRangeStudy;
  // The workers that run (the solve's, the meshing's, the range's): waited
  // for when the window closes.
  QList<QPointer<QThread>> m_simulationThreads;
  QString m_simulationStudy;
  simulate::ResultsMesh m_simulationShown; // in the view
  bool m_simulationCurrent = false;         // of the design as it is
  bool m_simulationKept = false;            // Results' OK kept them
  // The studies' Show eyes and the results that follow the current study
  // (mitcad#5924; simulate/MainWindowSimulateEyes.cpp, app/COMMANDS.md
  // "Simulation results: a Show eye on each study"). One study's results at
  // a time: its eye on in the Browser (BrowserPanel::setSimulationResultsShown,
  // told by setSimulationShown). m_simulationResultsOn is the session's
  // switch: on by an eye turned on, Results' OK, Show Mesh, Show Shape, an
  // airflow's and a drop study's Solve and the end of a vibration's
  // (mitcad#6852); off by Hide Results and the shown study's eye turned off;
  // while it is on, followSimulationResults shows the current study's results
  // whenever the current study changes (a tab change, a row picked, a new, copied or
  // edited study), none for a study without results. View state, not
  // model commands: no undo step.
  bool m_simulationResultsOn = false;
  // Show Results / Hide Results, Mesh Edges and Supports and Loads as
  // commands (mitcad#8158). The studies whose symbols were hidden with their
  // results, until shown again or while a support's or load's panel is open;
  // those whose symbols are drawn over their mesh, and whether they are now.
  QSet<QString> m_simulationSymbolsHidden;
  QSet<QString> m_simulationSymbolsOnMesh;
  bool m_simulationSymbolsDrawnOnMesh = false;
  bool simulationMeshInView() const;
  bool simulationSymbolsOverMesh() const;
  QString simulationSymbolsStudy() const;
  bool simulationSymbolsOffered() const;
  bool simulationSymbolsShown() const;
  void toggleSimulationSymbols();
  void toggleSimulationResults();
  // The three commands' name and check marks as the view is.
  void syncSimulationResultActions();
  // The study followSimulationResults last tried and found without
  // results: not asked again until the current study changes or a solve
  // ends.
  QString m_simulationFollowed;
  // What each study showed last in the session: the Results panel's
  // simulation_field request with its `view` and `markers`, or `{"mesh":
  // <Show Mesh's request>}`; a study shown again shows the same.
  QHash<QString, QJsonObject> m_simulationDisplays;
  QString m_loggedSimulationShown;
  // The results in the view: m_simulationShown set, drawn, and the
  // Browser's eyes and the log told ("Simulation results shown: Static1").
  // `drawn` false: all but the drawing (showSimulationField's `moving`).
  void setSimulationShown(const simulate::ResultsMesh& mesh, bool drawn = true);
  // The results taken off the view, their animations stopped.
  void clearSimulationShown();
  // A study's eye clicked in the Browser (runSimulationAction "eye").
  void simulationStudyEye(const QString& study);
  // The current study's results shown while the switch is on.
  void followSimulationResults();
  // The tab shown: an open Results or Show Mesh panel closed as Cancel on
  // a study type's tab, then the results follow.
  void followSimulationResultsTab();
  // A study's results as it showed them last, else its type's default
  // (Temperature for a thermal study, the shape for a topology study);
  // false when it has none (read from the results folder as Solve reads
  // them when the session has none).
  bool showSimulationStudy(const QString& study);
  // Show Mesh's request drawn; why not, empty when drawn.
  QString showSimulationMesh(const QJsonObject& request);
  // Whether the session or the results folder has results of the study.
  bool simulationStudySolved(const QString& study);
  // Whether a study without results has a mesh its eye can show
  // (mitcad#6969): as it was shown last, else as Show Mesh opens.
  bool simulationMeshToShow(const QString& study);
  // The Simulate commands' shared checks (mitcad#5947, app/COMMANDS.md
  // "Simulate: the bar and the card per study type"): what a command needs
  // of the shown tab's study (simulationStudy). applySimulationNeeds sets
  // each command's `enabled` and `disabledReason` from its needs;
  // simulationMissing says the first need not met in words ("solve the
  // study first"), empty when every one is. Whether a study is solved is
  // read once per study and kept until the design, the tab or a solve
  // changes (m_simulationSolvedKnown, cleared by followSimulationGlyphs and
  // at a solve's end).
  enum class SimulationNeed {
    Bodies,       // the design has a body (New Study)
    Study,        // a study of the shown tab's type
    Solved,       // that study solved
    Thermal,      // a thermal study
    Eigen,        // a modal or buckling study
    Nonlinear,    // a nonlinear study
    Topology,     // a topology study
    TwoBodies,    // the study has two bodies, or is a nonlinear one (Contact)
    NotSolving,   // that study is not being solved (Solve)
    ResultsToShow, // results in the view, or a study with some (Show Results)
    EdgesToShow,   // results on a solid mesh in the view (Mesh Edges)
    Symbols,       // supports or loads to draw (Supports and Loads)
    PrintStrength, // a print strength study (mitcad#5986)
    Mechanical,   // a study that takes supports and loads (not a thermal one)
    Weight,       // a study that takes gravity (not a topology one)
    Static,       // a static study (Idealise)
    Bolts,        // a static or thermal stress study (Bolt, Find Bolts)
    Meshed,       // a study solved on an element mesh (no flow study)
    Turning,      // a study that takes a rotation (Rotation, Propeller Load)
    Winged,       // a study that takes an aircraft's loads (mitcad#8144)
    Flow,         // a study that compares its results (simulate::listsParameters)
    Kept,         // a flow study with a kept result (Compare Results)
    Aerodynamics, // each kind of flow study
    Propeller,
    WindTurbine, // mitcad#8139
    Fan,         // mitcad#8138
    Pump,
    Airflow,
    MeshMade,     // a mesh, of a solve or of Generate Mesh (Show Mesh)
    Loads,        // the study has a load (Load Cases)
    Springs, // a study that takes an elastic support (mitcad#6151)
    Masses,  // a study that takes a point mass
    Fatigue, // a fatigue study (mitcad#6150)
    ToShow,  // solved, or being solved with load steps kept (mitcad#6969)
    Vibration, // a vibration study (mitcad#6852)
    SolvedOrSolving, // that study solved, or being solved (Convergence, mitcad#7002)
    Drop,    // a drop study (mitcad#7011)
    Loaded,  // a study that takes loads (not a drop one)
    Held,    // a study whose bodies can be held (not one that falls)
    Loudspeaker, // a loudspeaker study (mitcad#7998)
  };
  QString simulationMissing(const std::vector<SimulationNeed>& needs);
  void applySimulationNeeds();
  bool simulationTabStudySolved();
  QHash<QString, bool> m_simulationSolvedKnown;
  // Modal and buckling studies (mitcad#3276; simulate/MainWindowSimulateModes.cpp,
  // app/COMMANDS.md "The Simulate workspace"): Study Settings (the modes, the
  // frequency range, the load case), and Results' Animate: the shown mode
  // shape moved back and forth by a timer; an empty field stops it.
  CommandDef simulationSettingsCommand();
  // `swing`: a mode shape moved to both sides; false: a static deformed
  // shape moved from rest to its places and back (mitcad#3352).
  void animateSimulationMode(const QJsonObject& field, bool swing = true);
  // An animation played from `phase` (0 to 1 a full swing); a vibration
  // study's shape with its phase too (mitcad#6852).
  void startSimulationAnimation(const simulate::ModeAnimation& animation, double phase);
  void stopSimulationAnimation();
  QTimer* m_simulationAnimationTimer = nullptr;
  simulate::ModeAnimation m_simulationAnimation;
  double m_simulationAnimationPhase = 0.0;
  // Nonlinear studies (mitcad#3279; simulate/MainWindowSimulateNonlinear.cpp,
  // app/COMMANDS.md "The Simulate workspace"): Nonlinear Settings (large
  // displacements, the load steps, the load case), Plasticity (the bodies
  // that yield and how they harden), Convergence (the residual per
  // iteration of every load increment, and why a study stopped short of
  // its full load), Load–Displacement (the curve at a point), a solve's
  // steps in the log and its stop in the message band, and Results'
  // Animate Steps: the load steps shown one after another by a timer; an
  // empty field stops it.
  void registerSimulateNonlinearCommands();
  CommandDef simulationNonlinearCommand();
  CommandDef simulationPlasticityCommand();
  CommandDef simulationConvergenceCommand();
  CommandDef simulationCurveCommand();
  // Logs a solve's steps; true when it stopped short of the full load and
  // said so in the message band.
  bool reportNonlinearSolve(const QString& study, const QJsonObject& result);
  // Convergence during a solve (mitcad#7002). m_convergenceLive is the
  // running (or last cancelled or failed) nonlinear solve as the panel shows
  // it: its `study`, the increments ended so far as the `history`, the
  // `running` step's line and whether it is `solving`; empty for another
  // study's solve and once one has results. beginNonlinearSolve starts it,
  // followNonlinearSolve (the solve's progress timer) adds the increments
  // `ended` since the last call, endNonlinearSolve leaves the results in its
  // place, or the increments that ended; each shows it in an open
  // Convergence panel.
  void beginNonlinearSolve(const QString& study);
  void followNonlinearSolve(const QString& study, const QJsonArray& ended, const QString& running);
  void endNonlinearSolve(const QString& study, bool solved);
  void refreshConvergence();
  // The panel's state: the live solve's, else the results' history, with
  // the log lines of what is new in it.
  void fillConvergence(CommandState& state, const QString& study);
  QJsonObject m_convergenceLive;
  void animateSimulationSteps(const QJsonObject& field);
  // The load steps a nonlinear study has kept while it is solved
  // (mitcad#6969, app/command-notes/simulation-steps-so-far.md): how many the
  // running solve of `study` has; a results query that asks for them, when
  // its study is being solved.
  int simulationStepsKept(const QString& study) const;
  QJsonObject withStepsSoFar(QJsonObject request) const;
  // The solve's timer: each new step drawn, as far as showStepsSoFar may
  // (false: not now). refreshStepsPanel gives an open Results panel of the
  // study its results again.
  void followSimulationSteps(SimulationSolveRun& run, const QJsonObject& nonlinear);
  bool showStepsSoFar(const QString& study);
  bool refreshStepsPanel(const QString& study);
  // What the study's display says of an earlier solve's steps, dropped; the
  // steps taken off the view after a solve without results.
  void forgetStepsSoFar(const QString& study);
  void endStepsSoFar(const QString& study);
  // A plastic body's Browser row (mitcad#3354): "edit" opens Plasticity on
  // the body with its law, "delete" makes it elastic again (the study
  // without its entry, one undo step).
  void runPlasticBodyAction(const QString& action, const QJsonObject& study, const QString& body);
  QTimer* m_simulationStepTimer = nullptr;
  simulate::StepAnimation m_simulationSteps;
  int m_simulationStepTick = 0;
  // Show Mesh, the results' markers and the study's report (mitcad#3352;
  // simulate/MainWindowSimulateReport.cpp, app/COMMANDS.md "The Simulate
  // workspace: mesh, markers and the report"): Show Mesh colors the solved mesh
  // by its elements' quality with its edges and its worst elements marked
  // (simulation_mesh); Results' Min and Max marks the lowest and highest
  // values (m_simulationMarkers, read by showSimulationField); Save
  // Report… writes the simulation_report page with a picture of the view
  // as HTML or PDF, Print Report… prints it.
  void registerSimulateReportCommands();
  CommandDef simulationShowMeshCommand();
  // Whether Show Mesh is Hide Mesh now (mitcad#6725): the current study's
  // mesh is in the view and no panel is open; its name, tooltip and label.
  bool showMeshHides() const;
  void syncShowMeshAction();
  // The results or the mesh taken off the view, the study's eye and the
  // session's switch off; `by` for the log ("Hide Results").
  // `symbols`: the study's supports and loads with them, until they are shown
  // again (mitcad#8158).
  void hideSimulationResults(const QString& by, bool symbols = false);
  void saveSimulationReport(const QString& study);
  void printSimulationReport(const QString& study);
  // The views chosen for the report (mitcad#5179; Add View to Report,
  // Clear Report Views): per study, each view's picture as the view showed
  // it with its title and legend, in the order added; kept while the design
  // is open, a new solve of the study drops its own.
  struct SimulationReportView {
    QString study;
    QString title;
    QString legend;
    QImage image;
    // The lowest and highest values and the probes' for the table under it,
    // empty without one, and the parts a PDF or an SVG of it is drawn from
    // (mitcad#6974).
    std::vector<std::pair<QString, QString>> values;
    std::shared_ptr<const simulate::ReportPicture> picture;
  };
  std::vector<SimulationReportView> m_simulationReportViews;
  // The identity each study's name had last, and what a study that is gone
  // had, by its identity: what it showed last, its report views and a drop's
  // moment (mitcad#7414).
  struct AsideStudy {
    QString name;
    QJsonObject display;
    std::vector<SimulationReportView> views;
    std::optional<double> moment;
  };
  QHash<QString, qint64> m_simulationIdentities;
  QHash<qint64, AsideStudy> m_simulationAside;
  // The study's report pictures: its chosen views, or the current view
  // when none was chosen and the view shows the study's results or mesh.
  std::vector<SimulationReportView> simulationReportPictures(const QString& study);
  // After them the charts the study's Results panel shows (mitcad#8145), as it
  // showed them last: along the path, and an external flow's around its section.
  std::vector<SimulationReportView> simulationReportCharts(const QString& study) const;
  // Add View to Report's panel (mitcad#6974): what the picture has, kept
  // between uses (simulate/ReportPicture.hpp). simulationReportView makes one
  // of the results in the view, none when it cannot be rendered.
  CommandDef simulationAddReportViewCommand();
  // simulationReportInclude: the choices kept, or as the view is.
  simulate::ReportInclude simulationReportInclude() const;
  bool addSimulationReportView(const simulate::ReportInclude& include);
  std::optional<SimulationReportView> simulationReportView(const QString& study,
                                                           const simulate::ReportInclude& include);
  // Whether the view draws the mesh's edges and the marks: what a choice never
  // made starts as.
  bool simulationShowsMeshEdges() const;
  // Save Report's views as a PDF and an SVG each beside the report
  // ("Static1-view-1.pdf"), a color bar of its own as two more
  // ("Static1-view-1-color-bar.pdf", mitcad#7830); false when one is not
  // written or the user keeps the files that are there.
  bool saveSimulationReportViews(const QString& report, const std::vector<SimulationReportView>& pictures);
  int simulationReportViewCount(const QString& study) const;
  // The report with `pictures` as drawings, to be laid out on paper
  // (simulate/ReportPages.hpp), and its title; none with the reason in the
  // message band.
  std::optional<simulate::ReportPages> simulationReportPages(const QString& study,
                                                             const std::vector<SimulationReportView>& pictures,
                                                             QString& title);
  bool m_simulationMarkers = true;
  // The Results panel's legend range and bands (mitcad#5178), applied by
  // showSimulationField.
  QJsonObject m_simulationView;
  // The current study's glyphs in the view in the Simulate workspace, and the
  // probes Results picks on the bodies (mitcad#3881;
  // simulate/MainWindowSimulateGlyphs.cpp, app/COMMANDS.md "The Simulate
  // workspace: glyphs, probes and sections"): followSimulationGlyphs reads
  // simulation_glyphs after every change of the design and of the tab;
  // shown while the Simulate workspace is (mitcad#5712);
  // simulationProbeAt is a pick's point in the design's coordinates, an
  // empty array without one.
  void followSimulationGlyphs();
  // They alone, with the open panel's support or load (mitcad#6728). Asked
  // of the model off the UI thread (mitcad#8221, GitHub #2214: a heavy
  // body's triangulation held the window): the view keeps what it draws of
  // the study until the answer, and an answer older than the latest call is
  // dropped.
  void showSimulationGlyphs();
  // What it wants drawn, none once drawn.
  std::optional<simulate::GlyphsWanted> m_simulationGlyphsWanted;
  QString m_simulationGlyphsStudy;             // whose are drawn or wanted
  quint64 m_simulationGlyphsAsked = 0;         // counts what was wanted
  quint64 m_simulationGlyphsReading = 0;       // the one the running job reads, 0: none runs
  ModelJob* m_simulationGlyphsJob = nullptr;   // that job
  bool m_simulationGlyphsQueued = false;       // a read waits for the idle model
  void askSimulationGlyphs();
  void readSimulationGlyphs();
  // Draws `glyphs` in place of what is drawn and wanted.
  void drawSimulationGlyphs(const simulate::GlyphSet& glyphs, bool over);
  // For the UI tests: what the panel's own one has now.
  void logSimulationGlyphPreview(const simulate::GlyphSet& glyphs, const QString& name) const;
  QJsonArray simulationProbeAt(const SelectionItem& item) const;
  // The probes a Results panel picked or cleared kept with the current study
  // (simulate/PickedProbes.hpp), one undo step that leaves its results as they
  // are; false when refused.
  bool keepSimulationProbes(const CommandState& state);
  // Topology studies (mitcad#3281; simulate/MainWindowSimulateTopology.cpp,
  // app/COMMANDS.md "The Simulate workspace: topology studies"): Topology
  // Settings (the target, kept regions, obstacles and manufacturing
  // constraints), Optimization History, Show Shape and Make Body; a solve's
  // shape shown as it goes (showTopologyShape with the iteration, 0 for the
  // final shape) and its
  // end reported (true when the study is a topology study and it said so).
  void registerSimulateTopologyCommands();
  CommandDef simulationTopologyCommand();
  CommandDef simulationTopologyHistoryCommand();
  // Print Strength studies (mitcad#5986, simulate/MainWindowSimulatePrint.cpp):
  // Print Settings and Use in Print Settings.
  void registerSimulatePrintCommands();
  CommandDef simulationPrintSettingsCommand();
  // Optimize Infill (mitcad#6068, simulate/MainWindowSimulateInfill.cpp):
  // its panel; a solve's optimized infill reported (true when it has one);
  // Use in Print Settings of a study that optimizes its infill (true when
  // the study does, whether the model took it or refused it).
  CommandDef simulationInfillCommand();
  bool reportInfillSolve(const QString& study, const QJsonObject& result);
  // The end of a search for the lightest shape or print (mitcad#6645) in
  // the log and the message band; `share` of the design space or the mean
  // infill, 0 to 1. `warnings`: sentences said after it, which make it a
  // warning (what the voxels change of a shape, mitcad#6634).
  void reportLightest(const QString& study, const QJsonObject& lightest, double share,
                      const QStringList& warnings = {});
  bool useSimulationInfill(const QJsonObject& study);
  void showTopologyShape(const QString& study, const QJsonObject& shape, int iteration);
  // The status line of a running topology study.
  QString topologyProgressText(const QString& study, const QJsonObject& topology) const;
  bool reportTopologySolve(const QString& study, const QJsonObject& result);
  // The flow studies' shared base (mitcad#6074, mitcad#6123;
  // simulate/FlowStudyPanels.cpp and FlowStudyCompare.cpp, app/COMMANDS.md
  // "The Simulate workspace: flow studies"). registerFlowStudyCommands adds
  // the commands their tabs share (Design Parameters, Keep Result, Compare
  // Results, Parameter Range); each kind's own file adds its kind with
  // addFlowStudyKind and its panels.
  void registerFlowStudyCommands();
  void addFlowStudyKind(const simulate::FlowStudyKind& kind);
  // The kind of a study by the study's name; null for a study that is no
  // flow study, or whose kind has no UI.
  const simulate::FlowStudyKind* flowStudyKind(const QString& study) const;
  // A kind's Results panel. OK keeps the picture in the view, Cancel takes
  // it off, as the other studies' Results.
  CommandDef flowResultsCommand(const simulate::FlowResults& results);
  // The Design parameters section: append its inputs to a panel's and call
  // fillFlowParameters from the panel's `init` and `modelChanged`. A
  // parameter added, removed or changed there goes into the design at once,
  // each its own undo step, and Cancel of the panel does not take it back.
  // The panel's `build` calls followFlowParameters, which sees a row taken
  // out. The commands run once the panel's own event is over.
  std::vector<InputDef> flowParameterInputs();
  void fillFlowParameters(CommandState& state, const QString& study);
  void followFlowParameters(const CommandState& state);
  // Draws a flow study's results by what it showed last (its kind's `show`);
  // false when it has none. Called by showSimulationStudy.
  bool showFlowStudy(const QString& study);
  // The open flow panel's inputs read again: after a solve, a range's step
  // or a change of the design.
  void refreshFlowPanel();
  // Keep Result, Use These Values (of a kept result, or of the range's
  // `step` from 1 when `result` is empty), Rename and Delete; each one undo
  // step, refused in words in the message band.
  bool keepFlowResult(const QString& study, const QString& name);
  bool useFlowValues(const QString& study, const QString& result, int step = 0);
  bool renameFlowResult(const QString& study, const QString& result, const QString& name);
  bool deleteFlowResult(const QString& study, const QString& result);
  // The answers read for a panel; empty when the query is refused.
  QJsonObject flowQuery(const char* query, const QString& study, const QJsonObject& fields = {});
  // A range solved on a worker thread, on a copy of the design: its steps in
  // the status line and, while Parameter Range is open, in its table.
  void solveFlowRange(const QString& study, const QJsonArray& parameters);
  // Parameter Range's inputs read again: the parameters (not when only the
  // best step's number was `chosen` anew), the last range and its best step.
  void fillFlowRange(CommandState& state, bool chosen);
  // The values of a static study's Aircraft Loads that range takes too
  // (mitcad#8144); none for another kind of study.
  QJsonArray aircraftLoadParameters(const QString& study);
  void cancelFlowRange();
  CommandDef flowParametersCommand();
  CommandDef flowKeepCommand();
  CommandDef flowCompareCommand();
  CommandDef flowRangeCommand();
  // What the section's rows ask for, run after the panel's event: the names
  // listed (`names` empty and `list` true: none), then `values` by name.
  void applyFlowParameters(const QString& study, bool list, const QStringList& names, const QJsonObject& values);
  // Whether a command is a flow kind's Results panel (its preview owns the
  // view while it is open), or any panel that shows a flow study's state.
  bool flowResultsPanel(const QString& id) const;
  bool flowPanel(const QString& id) const;
  // Solves a solved flow study again after a change of the design made from
  // it, where its solve is quick (simulate::solvesAtOnce); after the solve
  // that runs now when there is one.
  void solveFlowStudyAgain(const QString& study);
  // What the shared solve does for a flow study: its progress in the status
  // line and its end; true when it said it.
  bool flowStudySolving(const QString& study, const QJsonObject& progress);
  bool flowStudySolved(const QString& study, const QJsonObject& answer);
  // A settings panel's own picture in the view (a blade's section, the
  // wind's arrow): a mesh with a scene alone; an empty one gives the view
  // back to what the current study showed.
  void showFlowSetting(const simulate::ResultsMesh& mesh);
  bool m_flowSettingShown = false;
  struct FlowRangeRun;
  std::shared_ptr<FlowRangeRun> m_flowRange;
  std::vector<simulate::FlowStudyKind> m_flowKinds;
  // A study to solve again once the solve that runs ends: a parameter was
  // changed meanwhile.
  QString m_flowSolveAgain;
  // Propeller studies (mitcad#6074, simulate/MainWindowSimulatePropeller.cpp):
  // Operating Point, Results, and the Rotation and Propeller Load of a
  // strength study.
  void registerSimulatePropellerCommands();
  QString showPropellerResults(const QString& study, const QJsonObject& display);
  CommandDef propellerPointCommand();
  CommandDef propellerLoadCommand();
  CommandDef rotationLoadCommand();
  // Elastic Support and Point Mass (mitcad#6151,
  // simulate/MainWindowSimulateConditions.cpp).
  void registerSimulateConditionCommands();
  CommandDef elasticSupportCommand();
  CommandDef pointMassCommand();
  // What both studies of a rotor's blades do (simulate/RotorPanels.cpp):
  // `rotor` is the log's word for it, "Propeller" or "Wind turbine".
  // The blades of the shown study's bodies into the panel, read with
  // `set` (the query's own fields) in place of what the study has set.
  void readRotorBlades(CommandState& state, const QString& rotor, const QJsonObject& set = {});
  // The axis picked in the panel; empty: found on the bodies, or no pick yet.
  QJsonObject rotorAxis(const CommandState& state) const;
  // OK: `point` with the axis becomes the study's `part` ("propeller").
  // `query` reads the rotor again with it, to say at once when it cannot.
  bool acceptRotorPoint(const CommandState& state, const QString& rotor, const QString& part, QJsonObject point,
                        const QString& query = QStringLiteral("simulation_blade"));
  // The bodies colored along the radius in the design's units; why there are
  // none, in words.
  QString readRotorField(const QString& study, const QJsonObject& display, const QString& kind,
                         simulate::ResultsMesh& mesh);
  // Wind turbine studies (mitcad#8139,
  // simulate/MainWindowSimulateWindTurbine.cpp): Operating Point and Results.
  void registerSimulateWindTurbineCommands();
  QString showWindTurbineResults(const QString& study, const QJsonObject& display);
  CommandDef windTurbinePointCommand();
  // Fan studies (mitcad#8138, simulate/MainWindowSimulateFan.cpp): Operating
  // Point and Results. `readFan` reads the shown study's fan into the panel,
  // with `set` (the query's own fields) in place of what the study has set.
  void registerSimulateFanCommands();
  QString showFanResults(const QString& study);
  void readFan(CommandState& state, const QJsonObject& set = {});
  CommandDef fanPointCommand();
  // Pump studies (mitcad#6075, simulate/MainWindowSimulatePump.cpp):
  // Operating Point and Results.
  void registerSimulatePumpCommands();
  QString showPumpResults(const QString& study);
  CommandDef pumpPointCommand();
  // Airflow studies (mitcad#6076, simulate/MainWindowSimulateAirflow.cpp,
  // app/COMMANDS.md "The Simulate workspace: External Flow"): Incoming Flow with the arrow
  // in the view and what a solve will take, and External Flow Results.
  void registerSimulateAirflowCommands();
  CommandDef airflowWindCommand();
  CommandDef airflowResultsCommand();
  // The study's `airflow` part from the Incoming Flow panel; `why` and `input` when
  // it is not complete.
  QJsonObject airflowWindOf(const CommandState& state, QString* why, QString* input) const;
  // The way a picked face, edge or axis gives the wind, in the design;
  // empty without one.
  QJsonArray airflowPickedDirection(const SelectionItem& item, bool reversed) const;
  // The wind's arrow and the ground under the study's bodies, for `wind`.
  simulate::GlyphSet airflowGlyphs(const QString& study, const QJsonObject& wind) const;
  void fillAirflowResults(CommandState& state, const QJsonObject& answer, bool opening);
  void addAirflowProbe(const SelectionItem& item, CommandState& state);
  QJsonObject airflowDisplay(const QString& study) const;
  QString airflowProbeText(const QString& study, const QString& name, const QJsonArray& at) const;
  // The answers behind the panel's two charts (mitcad#8145), asked for by a
  // display with a Section or a Path: {} without one, and {"refused": why} in
  // words where the model gives none.
  struct AirflowCurveAnswers {
    QJsonObject section;
    QJsonObject path;
  };
  AirflowCurveAnswers airflowCurveAnswers(const QString& study, const QJsonObject& display) const;
  AirflowCurveAnswers m_airflowCurves; // of the picture shown last
  // The kind's hooks (FlowStudyKind): its picture, the flow while it is
  // solved, and the end; beginAirflowSolve as any study's solve starts (does
  // nothing for another kind), endAirflowSolve when a solve gave nothing.
  QString showAirflow(const QString& study, const QJsonObject& display);
  bool airflowSolving(const QString& study, const QJsonObject& progress);
  bool airflowSolved(const QString& study, const QJsonObject& answer);
  void beginAirflowSolve(const QString& study);
  void endAirflowSolve(const QString& study);
  // Check of an airflow study without problems: what the solver refuses,
  // else that it is ready, with what the drag is worth and what every
  // airflow leaves out.
  void checkAirflow(const QString& study);
  // The dots of Animate moved while the shown results have them.
  void followAirflowDots();
  QTimer* m_airflowDotTimer = nullptr;
  double m_airflowDotPhase = 0.0;
  // Since when the picture of the dots in the view was given, whether the
  // window has not shown it yet, and how long the last one took to (ms).
  QElapsedTimer m_airflowDotShown;
  bool m_airflowDotWaiting = false;
  qint64 m_airflowDotDrawn = 0;
  // The running solve's picture: when it was looked for last, what that
  // took (ms), and how far its flow was (body lengths; -1: none drawn yet).
  struct AirflowSolve {
    QString study;
    QElapsedTimer looked;
    qint64 cost = 0;
    double travel = -1.0;
  };
  AirflowSolve m_airflowSolve;
  // The Incoming Flow panel's estimate and warning, and whether it took the study's
  // results off the view.
  QString m_airflowEstimate;
  QString m_airflowWarning;
  bool m_airflowWindHidResults = false;
  // Aerodynamics studies (mitcad#6073, mitcad#6077, app/COMMANDS.md "The
  // Simulate workspace: Aircraft"). MainWindowSimulateAero.cpp: the
  // aircraft as read off its bodies (`why` in words when it cannot be), its
  // `aerodynamics` object written back whole, the lines that say what was
  // read, the set-up panels and the Browser's rows ("surface:Wing").
  void registerSimulateAerodynamicsCommands();
  bool isAircraftStudy(const QString& study) const;
  QJsonObject aircraftRead(const QString& study, QString* why = nullptr);
  bool putAircraft(const QString& study, const QJsonObject& aircraft, const char* what);
  QStringList aircraftReadLines(const QJsonObject& read) const;
  bool runAircraftRowAction(const QString& action, const QJsonObject& study, const QString& item);
  CommandDef aircraftSurfacesCommand();
  CommandDef aircraftControlsCommand();
  CommandDef aircraftBalanceCommand();
  CommandDef aircraftConditionsCommand();
  // MainWindowSimulateAeroResults.cpp: Results and Flight Modes. The field
  // and the air forces are kept while the sliders move; a new solve, a
  // change of the design and a panel opened drop them.
  struct AeroPicture {
    QString key; // study, quantity and flight or stall; empty: none
    simulate::ResultsMesh mesh;
    QJsonArray along;    // the field's, for the strips of another flight
    QJsonObject results; // the simulation_results answer
    bool current = false;
  };
  struct AeroForces {
    QJsonObject request;
    QJsonObject answer;
    QString why; // refused, in words
  };
  AeroPicture m_aeroPicture;
  AeroForces m_aeroForces;
  void showAircraftScene(const simulate::FlowScene& scene);
  void dropAircraftPicture();
  const AeroForces& aircraftForces(const QString& study, const QJsonObject& flight);
  QString showAerodynamicsResults(const QString& study, const QJsonObject& display);
  CommandDef aerodynamicsResultsCommand();
  // A strength study's load from an aircraft study (mitcad#8144,
  // simulate/MainWindowSimulateAircraftLoad.cpp).
  CommandDef aircraftLoadCommand();
  CommandDef flightModesCommand();
  // A flight mode as a moving picture, or an empty one to stop; why not.
  QString playFlightMode(const QString& study, const QJsonObject& mode, double size);
  void showFlightPose(const simulate::FlightPose& pose);
  double m_flightModeSpan = 0.0;
  simulate::FlightAircraft m_flightModeAircraft;
  simulate::FlightMotion m_flightMotion;
  QTimer* m_flightModeTimer = nullptr;
  QElapsedTimer m_flightModeClock;
  // MainWindowSimulateFlight.cpp: Test Flight, its panel under the view and
  // its flight; `keepDock`: another flight follows at once.
  CommandDef testFlightCommand();
  void openTestFlight();
  void fillFlightDock();
  void putFlightStart();
  void resetTestFlight(const QString& what);
  void playTestFlight(bool on);
  void showTestFlight(double seconds);
  void testFlightKey(int key, bool pressed);
  void readTestFlightGamepad();
  void endTestFlight(const QString& why, bool keepDock = false);
  struct TestFlight;
  std::shared_ptr<TestFlight> m_testFlight;
  QPointer<FlightDock> m_flightDock;
  // Load cases, forces by geometry, reactions and the mesh before the solve
  // (mitcad#6149, app/COMMANDS.md "The Simulate workspace: load cases,
  // forces by geometry, reactions and the mesh before the solve").
  // MainWindowSimulateLoadCases.cpp: the Load Cases panel, and the Load Case
  // choice of a new load's panel, shown while the study has cases.
  void registerSimulateLoadCaseCommands();
  CommandDef simulationLoadCasesCommand();
  InputDef simulationLoadCaseInput();
  // MainWindowSimulateDirection.cpp: the Direction choice added to a load's
  // panel (a Force's, a Remote Load's or a Bearing Load's; nothing to
  // another's), and what it chose put into the load.
  void addLoadDirection(CommandDef& def, const QString& type);
  void putLoadDirection(const CommandState& state, const QString& type, QJsonObject& item) const;
  // MainWindowSimulateReactions.cpp: Results' table of the shown case's
  // reactions (`shownCase`: the name of the case the panel shows), a support
  // marked in the view while the pointer is on its line, and the supports'
  // faces read when the panel opens.
  InputDef simulationReactionsInput(std::function<QString(const CommandState&)> shownCase);
  void readSimulationSupports(const QString& study);
  QHash<QString, Selection> m_simulationSupportFaces;
  // MainWindowSimulateMesh.cpp: Generate Mesh on a worker thread with its
  // progress in the status line, then Show Mesh; cancelSimulationMeshing is
  // Cancel Solve's (false when nothing is being meshed). Whether the shown
  // tab's study has a mesh is read once, as m_simulationSolvedKnown is.
  void registerSimulateMeshCommands();
  void generateSimulationMesh(const QString& study);
  bool cancelSimulationMeshing();
  bool simulationTabStudyMeshed();
  struct SimulationMeshRun;
  std::shared_ptr<SimulationMeshRun> m_simulationMeshing;
  QHash<QString, bool> m_simulationMeshedKnown;
  // Mesh Settings' estimate of the elements the typed sizes (the study's
  // `mesh` as the model keeps it) give: asked by the panel's build, counted
  // on a worker thread once the sizes stay as they are, shown by its note.
  InputDef simulationMeshEstimateInput();
  void askSimulationMeshEstimate(const QString& study, const QJsonObject& mesh);
  void dropSimulationMeshEstimate();
  void countSimulationMesh();
  // A `simulation_mesh_estimate` request counted on a worker thread: `done`
  // is called on this one with the answer, or with why there is none. What
  // comes back asks the count to stop (mitcad#6426); empty when none runs.
  std::function<void()>
  countSimulationElements(const QByteArray& request,
                          const std::function<void(const QJsonObject& answer, const QString& refused)>& done);
  struct SimulationMeshEstimateRun;
  std::shared_ptr<SimulationMeshEstimateRun> m_simulationMeshEstimate;
  // Thermal studies over time (mitcad#6152;
  // simulate/MainWindowSimulateTransient.cpp, app/COMMANDS.md "The Simulate
  // workspace: thermal studies over time"): Thermal Settings, Temperature
  // over Time, a condition's inputs over time in the conditions' panels and
  // their CSV file, the unit a study's times are shown in, a picture's title
  // with its time, Results' Animate over Time (each picture asked for as it
  // first comes; an empty field stops it), what a study shows when its new
  // results have no such time, a solve's time in the status line and its end.
  void registerSimulateTransientCommands();
  CommandDef simulationThermalSettingsCommand();
  CommandDef simulationTemperatureHistoryCommand();
  simulate::QuantityUnit simulationTimeUnit(const QString& study) const;
  void addConditionTimeInputs(CommandDef& def, const QString& type);
  void loadConditionTimes(const QJsonObject& item, CommandState& state) const;
  // The condition's `time_table`, none for a constant one, or why the panel
  // does not give it.
  Built conditionTimes(const CommandState& state) const;
  void importConditionTimes(const QString& command, const QString& study);
  void nameSimulationTime(simulate::ResultsMesh& mesh, const QJsonObject& field) const;
  void animateSimulationTimes(const QJsonObject& field);
  void showSimulationTimePicture();
  void forgetSimulationTime(const QString& study, const QJsonObject& result);
  // The status line of a running study over time; empty for a steady one.
  QString simulationTimeProgress(const QString& study, const QString& stage, double fraction) const;
  // Logs a solve's steps and says its end; false for a steady study.
  bool reportOverTimeSolve(const QString& study, const QJsonObject& result);
  // Whether the study's results end at a cancelled solve's last time.
  bool simulationTimeUnfinished(const QString& study);
  QTimer* m_simulationTimeTimer = nullptr;
  QJsonObject m_simulationTimeField; // what the pictures show; empty: none
  std::vector<simulate::ResultsMesh> m_simulationTimePictures;
  double m_simulationTimeLast = 0.0;
  double m_simulationTimeLow = 0.0;
  double m_simulationTimeHigh = 0.0;
  int m_simulationTimeTick = 0;
  // Fatigue studies (mitcad#6150, simulate/MainWindowSimulateFatigue.cpp,
  // app/COMMANDS.md "The Simulate workspace: Fatigue"): Load Cycles, Fatigue
  // Settings and Fatigue Results; the study's `fatigue` part, and it written
  // back whole; its results on the bodies, why not in words.
  void registerSimulateFatigueCommands();
  CommandDef fatigueCyclesCommand();
  CommandDef fatigueSettingsCommand();
  CommandDef fatigueResultsCommand();
  QJsonObject fatigueValues(const QString& study) const;
  bool putFatigue(const QString& study, const QJsonObject& values);
  QString showFatigueResults(const QString& study, const QJsonObject& display);
  // Drop studies (mitcad#7011, simulate/MainWindowSimulateDrop.cpp,
  // app/command-notes/drop.md): Drop Test and Drop Test Results, and the
  // study's `drop` part.
  void registerSimulateDropCommands();
  CommandDef dropCommand();
  CommandDef dropResultsCommand();
  QJsonObject dropValues(const QString& study) const;
  // Check's line of a study that is ready: how long it takes to solve,
  // counted on a worker thread, with the check's `notes`. Counted beside a
  // solve's meshing too (beginDropSolve), and what is left of it told while
  // it runs (dropSolving, the kind's `solving`).
  void tellDropEstimate(const QString& study, const QStringList& notes);
  void beginDropSolve(const QString& study);
  bool dropSolving(const QString& study, const QJsonObject& progress);
  struct DropSolve {
    int run = 0; // counts the solves, so that an old one's answer says nothing
    QString study;
    QString stage;
    double seconds = 0.0;   // the solve's estimated time; 0: not known
    bool automatic = false; // no time is given: the solve ends when the impact is over
    QElapsedTimer clock;    // since the stage began
  };
  DropSolve m_dropSolve;
  int m_dropEstimateAsked = 0;
  // A solve's end: its new results start with their highest stress.
  void forgetDropDisplay(const QString& study, const QJsonObject& result);
  // The results in the view by `display` (Drop Test Results' `flow`); why not in
  // words. A picture at a moment, or of the whole time (-1).
  QString showDropResults(const QString& study, const QJsonObject& display);
  simulate::ResultsMesh dropPicture(int moment);
  // The results the pictures and the player read (none: not solved), the
  // place of the study's moment among those kept, and another moment chosen
  // in the player.
  struct DropMotion;
  std::shared_ptr<DropMotion> m_dropMotion;
  bool readDropMotion(const QString& study);
  int dropMomentOf(const QString& study) const;
  void goToDropMoment(int moment);
  QHash<QString, double> m_dropMoments; // each study's moment, s
  bool m_dropMomentWaits = false;       // for the model, which a job has
  // The player under the view, shown with a drop study's results only:
  // setSimulationShown hides it for any other picture (m_dropDrawing: this
  // one is a drop study's). Closed by hand it stays so until the results are
  // shown anew.
  void showDropPlayer(int moment);
  void hideDropPlayer();
  QPointer<DropPlayerDock> m_dropPlayer;
  bool m_dropPlayerClosed = false;
  bool m_dropDrawing = false;
  // Vibration studies (mitcad#6852, simulate/MainWindowSimulateVibration.cpp,
  // app/COMMANDS.md "The Simulate workspace: vibration studies"): Shaking,
  // Frequencies and Damping, and Vibration Results; the study's `vibration`
  // part, and it written back whole; what the last picture asked for that a
  // new solve no longer has taken off it; its results on the bodies, played
  // with their phases when the display says "animate", why not in words.
  void registerSimulateVibrationCommands();
  CommandDef vibrationShakingCommand();
  CommandDef vibrationDampingCommand();
  CommandDef vibrationResultsCommand();
  QJsonObject vibrationValues(const QString& study) const;
  bool putVibration(const QString& study, const QJsonObject& values);
  void forgetVibrationDisplay(const QString& study, const QJsonObject& vibration);
  QString showVibrationResults(const QString& study, const QJsonObject& display);
  // Loudspeaker studies (mitcad#7998, simulate/MainWindowSimulateLoudspeaker*.cpp,
  // app/command-notes/simulate-loudspeaker.md): Drivers and Driver Data, Box,
  // Loudspeaker Settings, Crossover, Fit to Target, Loudspeaker Results and
  // Save Response; the study's `loudspeaker` part read and written back
  // whole; Check with the time a solve takes; Driver Data on a component,
  // asked for from a menu or another panel; the air found, or the place of
  // its leak, and the results in the view, why not in words; and the
  // crossover's parts put into the bill of materials.
  void registerSimulateLoudspeakerCommands();
  CommandDef loudspeakerDriversCommand();
  CommandDef driverDataCommand();
  CommandDef loudspeakerBoxCommand();
  CommandDef loudspeakerSettingsCommand();
  CommandDef loudspeakerCrossoverCommand();
  CommandDef loudspeakerFitCommand();
  CommandDef loudspeakerResultsCommand();
  CommandDef loudspeakerSaveCommand();
  QJsonObject loudspeakerValues(const QString& study);
  bool putLoudspeaker(const QString& study, const QJsonObject& values, const char* panel);
  void checkLoudspeaker(const QString& study);
  QString driverComponentOf(const SelectionItem& item);
  void openDriverData(const SelectionItem& item);
  // A panel of a loudspeaker study in the place of Drivers or Results, which
  // asked for it.
  void openLoudspeakerPanel(const QString& id, const Selection& items);
  // The open Loudspeaker Results follow a change of the design made beside
  // them (the parameter table's, an agent's): each refresh.
  void followLoudspeakerResults();
  simulate::ResultsMesh loudspeakerBoxMesh(const QString& study, const QJsonObject& box, const QJsonObject& values);
  QString showLoudspeaker(const QString& study, const QJsonObject& display);
  void listLoudspeakerParts(const QString& study);
  // The Box panel's box of the ports picked so far, and what is wrong with it.
  QJsonObject m_loudspeakerBox;
  QString m_loudspeakerWarning;
  // The design's when the open Results read it last; -1 while they are to
  // read it again.
  qint64 m_loudspeakerRevision = -1;
  // The Library Manager and Submit to Community Library (mitcad#2776,
  // files/MainWindowLibraryManager.cpp): Library Manager… on Manage ›
  // Libraries and in Tools › Libraries, Submit to Community Library… in
  // Tools › Libraries (the manager, then its Submit dialog). (A Community
  // library's component is got in Insert from Library since mitcad#4070.)
  void registerLibraryManagerCommands();
  // `libraryDir`: the library to show first (Publish to Library's Library
  // Manager button, mitcad#2907); `parent`: the dialog it opens over, null
  // the window.
  void showLibraryManager(bool submit, const QString& libraryDir = QString(), QWidget* parent = nullptr);
  // The Docked layout's Command dock shown for a command's panel
  // (mitcad#2857, GitHub mitcad/Mitcad#918; MainWindowCommandDock.cpp).
  // watchCommandDock: the dock, and the user's own showing or hiding of it
  // (its toggle action, its close button) while a command is open.
  // revealCommandDock: a command's panel opened (startFeatureCommand); a
  // hidden dock is shown where it was, logged "Command dock: shown for the
  // Extrude panel". endCommandDockReveal: the command closed by OK or
  // Cancel (onCommandFinished); the dock it showed is hidden again
  // ("Command dock: hidden again after the command") unless the user
  // showed or hid it meanwhile ("Command dock: left as chosen during the
  // command"). Not the Floating layout (its card follows its page) nor the
  // AppKit frontend.
  void watchCommandDock(QDockWidget& dock);
  void revealCommandDock(const QString& command);
  void endCommandDockReveal();
  QDockWidget* m_commandDock = nullptr;
  bool m_commandDockRevealed = false; // shown for the open command, hidden at its end

  // The Docked status bar's three items in either layout (mitcad#2864,
  // GitHub mitcad/Mitcad#919): the summary of an explicit recompute
  // (Recompute All) also goes to the message band and the history, View ›
  // Message History opens the history whatever the band shows, and Help ›
  // Diagnostics shows the OpenGL renderer of the Docked readout.
  // Set by Recompute All for its run; reportRecompute takes it.
  bool m_recomputeSummaryWanted = false;
  // View › Message History (`view.message_history`): the session's
  // history opened above the band, the Docked history button or the
  // timeline (messageHistoryAnchor), also when the band is empty or shows
  // a message in full. Logged `Message history opened from the menu`.
  void openMessageHistory();
  QRect messageHistoryAnchor(QWidget** opener) const;
  // The Docked readout's text (`OpenGL: <renderer>`), empty before the 3D
  // view started; what Diagnostics shows.
  QString graphicsReadout() const;

  // Show Surrounding Bodies in the 3D view's context menu (mitcad#3114,
  // GitHub mitcad/Mitcad#989; MainWindowSurrounding.cpp, app/COMMANDS.md
  // "Show Surrounding Bodies"): the toggle of the right-clicked body
  // occurrence. On, it shows the bodies the design hides within 1 mm of it
  // (the surrounding_bodies query); off, it hides again those no other
  // toggle shows. The design's visibility is never changed: displayBodies
  // draws a body a toggle shows. Logged "Surrounding bodies of F1.b0 in
  // O1: shown 2" and "...: hidden again 2".
  void addSurroundingToggle(QMenu& menu, QStringList& entries, const SelectionItem& picked);
  void toggleSurroundingBodies(const BodyPlace& anchor);
  SurroundingReveals m_surrounding;

  // Undo and Redo from Edit Parameters (mitcad#3177, DocumentHost): the
  // command's keys now, and the command run as its key runs it (trigger).
  QList<QKeySequence> commandKeys(const QString& id) const override;
  void runCommandByKey(const QString& id) override;
  // Its tab chosen (mitcad#8100, ViewerVisibility.cpp), the keyboard left in
  // the window the edit comes from; asked for as the edit is made
  // (showForEditLater), it stays hidden when a tab was chosen since.
  std::function<void()> showForEditLater() override;
  void showForEdit();

  // Set All to Transparent in the Browser's context menus (mitcad#3286,
  // GitHub mitcad/Mitcad#901; MainWindowGroupSeeThrough.cpp, app/COMMANDS.md
  // "Set All to Transparent"): the groups drawn see-through for a while.
  // The design's Transparent settings, appearances and visibility are never
  // changed and nothing goes into Undo: displayBodies draws a body a group
  // covers see-through. Logged "Set All to Transparent on: O1" and "...
  // off: O1"; cleared with the document.
  bool isGroupSeeThrough(const SeeThroughGroup& group) const override;
  void setGroupSeeThrough(const SeeThroughGroup& group, bool on) override;
  GroupSeeThrough m_seeThrough;

  // Individual Opacity… in a component's Browser menu (mitcad#8085, GitHub
  // mitcad/Mitcad#2128; MainWindowInactiveOpacity.cpp): the view's levels,
  // cleared with the document.
  int globalOpacity() const override;
  std::optional<int> individualOpacity(const QString& component) const override;
  void setIndividualOpacity(const QString& component, std::optional<int> percent) override;

  // Cycle Bodies (mitcad#3251, GitHub mitcad/Mitcad#900 and #903;
  // MainWindowBodyCycle.cpp, app/COMMANDS.md "Cycle Bodies"): N in the 3D
  // view selects the shown body placements one at a time in the Browser's
  // order and reveals each in the Browser; View › Body Cycle's step choice
  // (remembered) draws the focused one or the others see-through for the
  // view alone (displayBodies asks m_bodyCycle). The press after the last
  // one and End Cycle end it. No document edit, no undo step; dropped with
  // the document. Logged "Cycle Bodies: F8.b0@O1, 3 of 7", "Cycle Bodies
  // opened: <rows>", "Cycle Bodies folded: <rows>", "Cycle Bodies ended:
  // <why>", "Cycle Bodies step: <step>".
  void registerBodyCycle();
  // The step commands' check marks as the step is (after createActions).
  void syncBodyCycleActions();
  // The placements the view shows now, in the Browser's order.
  QVector<CyclePlace> cyclePlaces() const;
  SelectionItem cycleItem(const CyclePlace& place) const;
  void cycleBodies();
  // The current placement selected and revealed; for the log its place
  // `at` (from 1) among the `shown` ones.
  void focusCyclePlace(int at, int shown);
  void endBodyCycle();
  // After the cycle ended: `last` its focus, `redraw` whether its looks
  // were drawn.
  void finishBodyCycle(const CyclePlace& last, bool redraw, const QString& why);
  void setBodyCycleStep(BodyCycle::Step step);
  // The document goes (resetCommandState).
  void dropBodyCycle();
  BodyCycle m_bodyCycle;
  QVector<BrowserPanel::OpenedRow> m_cycleOpened; // the Browser rows the cycle opened, and who had folded each

  // Export Turntable's exploded views and motion studies (mitcad#3840,
  // MainWindowTurntable.cpp; view/TurntableAnimation.hpp): the views and
  // studies for its dialog, the shown bodies posed at a frame's time (an
  // exploded view's placements as its playback shows them, a study's
  // preview as its playback makes it) and the design shown as it was after.
  void connectTurntableContent();
  bool poseTurntableExplode(const QString& name, double time, QString* error);
  bool poseTurntableStudy(const QString& name, double step, double previous, QString* error);
  // The bodies at an `explode_view` answer's places (with `placements`);
  // `lines` its trail lines in the design. The bodies moved.
  static int placeExploded(const QJsonObject& explode, std::vector<BodyDisplay>& bodies, std::vector<float>& lines);

  // The library looks' texture sets on the internet (mitcad#4092,
  // MainWindowLibraryTextures.cpp, materials/LibraryTextures.hpp): a look
  // that becomes used in the design gets its set, from the texture cache or
  // fetched, embedded with embed_library_texture once the model is idle.
  // displayBodies tells it the looks used at each full refresh.
  void setUpLibraryTextures();
  void noteLibraryLooks(const QJsonArray& appearances, const QSet<QString>& used) const;
  QString embedLibraryTexture(const QString& look, const QJsonObject& texture);
  LibraryTextures* m_libraryTextures = nullptr;

  // How many appearances displayBodies read last (mitcad#4367): only those
  // the bodies and faces use, logged with "Timing bodies instances".
  mutable int m_appearancesRead = 0;

public:
  LibraryTextures* libraryTextures() override { return m_libraryTextures; }

  // Warnings at the pointer (mitcad#4510, GitHub mitcad/Mitcad#1576,
  // MainWindowPointerNotice.cpp, framework/PointerNotice.hpp): with
  // Preferences › Display › Warnings at cursor on, a warning, or an action
  // refused while a command or a sketch is open, also shows beside the
  // pointer that asked for it; Show Warning History in the 3D view's, the
  // Browser's and the Timeline's context menus opens the warning history
  // at the click.
  bool warningHistoryOffered() const override;
  void openWarningHistory(const QPoint& global, QWidget* invoker) override;

private:
  // After showFeatureStatus posted `message`: a warning or a refusal also
  // beside the pointer, when the preference is on and there is an origin
  // and room for it; a warning shown there leaves the band its stub.
  void presentAtPointer(const QString& message, NoticeLevel level, bool refusal);
  // Whether an error is an action refused by the edit guard: the window's
  // changeBlockedReason or readOnlyReason.
  bool isActionRefusal(const QString& given, NoticeLevel level) const;
  // Adds Show Warning History to the 3D view's context menu at `global`.
  void addWarningHistoryEntry(QMenu& menu, QStringList& entries, const QPoint& global);
  PointerNotice* m_pointerNotice = nullptr;
  MessageHistory* m_warningHistory = nullptr;

  // The Object snap menu at a point prompt of the open 2D or 3D sketch
  // (mitcad#8194, MainWindowSketchSnapMenu.cpp): Shift + right-click in the
  // view, or the menu key. openSketchSnapMenu is false, and shows nothing,
  // where no point is asked.
  void setUpSketchSnapMenu();
  std::optional<sketch::SnapPrompt> sketchSnapPrompt() const;
  bool openSketchSnapMenu(const QPoint& global);

  // Cycling the sketch's drawing-tool families (mitcad#4711, GitHub
  // mitcad/Mitcad#1606, MainWindowSketchCycle.cpp,
  // sketch/SketchToolCycle.hpp): Cycle Lines, Cycle Rectangles, Cycle
  // Circles, Cycle Arcs, Next Sketch Tool and Previous Sketch Tool, without
  // default keys; their actions do not repeat while a key is held.
  void registerSketchToolCycleCommands();
  void setUpSketchToolCycleKeys();
  // The command of the sketch tool that runs, 2D (the checked one) or 3D;
  // "" for none or outside a sketch.
  QString runningSketchTool() const;
  // The running tool changed: its family's split button shows it, Next and
  // Previous Sketch Tool are enabled while it is a family's variant.
  void noteRunningSketchTool();
  // `id` a cycle command: starts the variant it gives through trigger()
  // (or nothing) and returns true; false for another command.
  bool runSketchToolCycle(const QString& id);
  // A held key's repeats that Qt does not mark start nothing.
  HeldKeyWatch* m_heldKeys = nullptr;

  // The pointer over a sketch's Browser row (mitcad#4947,
  // MainWindowBrowserHover.cpp). A sketch's curves and points in its
  // component's coordinates, with how many there are; read once per
  // document state (emptied by refreshScene), so that sweeping the pointer
  // down the rows queries the model once per sketch.
  struct BrowserSketchShape {
    TopoDS_Shape shape;
    int curves = 0;
    int points = 0;
  };
  // Its two looks (mitcad#6768): without its construction curves, and with
  // them while a command's input takes sketch curves.
  struct BrowserSketchShapes {
    BrowserSketchShape ordinary;
    BrowserSketchShape all;
  };
  // The sketch's shape in the look it has now, read when not cached yet
  // (`read` set then); null for a sketch that is not drawn: failed, rolled
  // back past the marker, suppressed, or the one sketch mode edits.
  const BrowserSketchShape* browserSketchShape(const QString& uid, bool* read = nullptr) const;
  // The view's shape of a "sketch" notice place: placed by `occurrence`,
  // else where the view shows the sketch (placingOccurrence).
  TopoDS_Shape browserSketchPlaced(const QString& uid, const QString& occurrence) const;
  // The row under the pointer drawn again in its other look: an input
  // started or stopped taking sketch curves (followConstructionPicks).
  void redrawBrowserSketchHover();
  mutable QHash<QString, BrowserSketchShapes> m_browserSketchShapes;
  BrowserNode m_browserSketchHover; // the sketch row under the pointer; empty off one
  bool m_browserSketchWaits = false;
  QString m_loggedBrowserSketch = QStringLiteral("none");

  // A sketch's work steps above the timeline (mitcad#5214, GitHub
  // mitcad/Mitcad#1705, browser/MainWindowSketchSteps.cpp; Preferences ›
  // Display › Sketch steps: Above the timeline). While a sketch is edited
  // the timeline stays in its place, read-only, the sketch marked, and the
  // step list (m_sketchItems) is above it: over the view above the strip's
  // card or dock (m_stepsAboveCard), or in a room at the top of the
  // timeline's place for the History list and for a strip in a window of
  // its own. Outside sketch mode a sketch's steps show in a card above its
  // cell or row (m_stepsPreviewCard) while the pointer rests on it or while
  // it is the one sketch selected in the timeline.
  void installSketchSteps();
  // Whether the step list replaces the timeline while a sketch is edited
  // (In place of the timeline, the default).
  bool sketchStepsReplaceTimeline() const;
  // While a sketch is edited with Above (`above`): the list above the
  // timeline, the edited mark and read-only on; else all of it undone.
  void followSketchStepsAbove(bool above);
  // The list back in the timeline's place (its stack), its room and card
  // gone.
  void takeSketchStepsBack();
  void placeSketchStepsAbove();
  // The pointer rests on a sketch's cell or row, or the timeline's
  // selection changed: the preview shown, moved or hidden.
  void requestSketchSteps(const QString& sketch, const QRect& anchor);
  void followSketchStepsSelection(const QStringList& uids);
  void showSketchStepsPreview(const QString& sketch, const QRect& anchor, const QString& cause);
  void placeSketchStepsPreview();
  void hideSketchStepsPreview();
  // The pointer left the cell or the preview: hidden a moment later unless
  // it came back or the sketch is the one selected.
  void sketchStepsPreviewLeft();
  // A preview's step under the pointer: its curves and points marked in
  // the view while the sketch is shown (the notice hover's places, source
  // "sketch steps").
  void highlightSketchSteps(const QString& sketch, const QStringList& curves, const QStringList& points);
  QPointer<GlassCard> m_stepsAboveCard;
  bool m_stepsMoved = false;  // the list out of the stack
  bool m_stepsInline = false; // in the place's top room
  int m_stepsRoomWindowHeight = 0; // its own window's height before the room
  QString m_loggedStepsAbove;
  QString m_loggedStepsPlace;
  QPointer<GlassCard> m_stepsPreviewCard;
  sketch::SketchItemList* m_stepsPreview = nullptr;
  QString m_stepsPreviewSketch;
  QRect m_stepsPreviewAnchor; // global
  QString m_stepsPreviewCause; // "hover" or "selected"
  QTimer* m_stepsPreviewHide = nullptr;
  bool m_stepsPreviewPointer = false; // the pointer is on the card
  // The shutdown of the steps (mitcad#5371), first in ~MainWindow: the
  // watches on widgets that may outlive the window's members (the
  // timeline, in a window of its own too, and the preview card hosted
  // there) go, the timeline's signals to the window are cut, the preview
  // card and its timer are deleted, so that a Hide or a move while the
  // windows close cannot call into the window's freed members.
  void releaseSketchSteps();
  // Those watches (PlaceWatcher, EventWatch), owned by the widgets they
  // watch; a gone one is null.
  QList<QPointer<QObject>> m_stepsWatches;
  QList<QMetaObject::Connection> m_stepsConnections; // the timeline's to this window
  // The History list's preview (mitcad#5817, GitHub mitcad/Mitcad#1829,
  // browser/MainWindowSketchSteps.cpp): at the top of the list, above its
  // buttons' row, never over its rows, buttons or marker
  // (placeSketchStepsPreviewOnList, false for the strip). In the design
  // window over the panel's title and what is above it; in a window of its
  // own in a room at the top of the timeline's place, the window grown
  // upward by it so that the buttons and rows stay where they are on the
  // screen (openSketchStepsPreviewRoom), and back when the card goes
  // (closeSketchStepsPreviewRoom). A selection's card comes after a
  // double-click's time (m_stepsSelectionWait, showSelectedSketchSteps).
  // sketchStepsPreviewHost: the window the card is over.
  bool placeSketchStepsPreviewOnList();
  void openSketchStepsPreviewRoom(int room);
  void closeSketchStepsPreviewRoom();
  void showSelectedSketchSteps();
  QWidget* sketchStepsPreviewHost();
  int m_stepsPreviewRoom = 0;   // the room's height at the top of the place
  int m_stepsPreviewRaised = 0; // how far its window moved up for it
  int m_stepsPreviewGrown = 0;  // and how much higher it grew
  QPointer<QWidget> m_stepsPreviewRoomWindow;
  QTimer* m_stepsSelectionWait = nullptr;
  QString m_stepsSelectionSketch;
  QString m_loggedStepsPreview;

  // Recover of a damaged DXF or DWG file (mitcad#5229,
  // files/MainWindowDraftRecover.cpp). offerDraftRecover: after a .dxf or
  // .dwg that could not be opened, asks whether to recover it (false for
  // another file: nothing asked, the failure still to be said);
  // openDrawingRecovered: opens such a file as File › Open does, read with
  // the model's `recover`; noteDraftRecovered: logs an import answer's
  // `recovered` and returns its status line words (empty without it);
  // connectDraftRecover: Recover typed on the drafting command line.
  bool offerDraftRecover(const QString& path, const QString& error);
  void openDrawingRecovered(const QString& path);
  QString noteDraftRecovered(const QString& name, const QJsonObject& answer);
  void connectDraftRecover();

  // Hide construction geometry of finished sketches (mitcad#5841,
  // MainWindowFinishedConstruction.cpp, sketch/FinishedConstruction.hpp).
  // showSketches gives every shown sketch's entities to
  // setShownSketchEntities, which leaves out the construction curves of the
  // sketches not edited while the preference is on and no command input
  // takes sketch curves, and keeps all of them in m_sketchDisplayFull, so
  // that a change of the preference or of the input's kinds draws them
  // again from there at once, without reading the model (a preview's job
  // may hold it). installFinishedConstruction connects the preference.
  void installFinishedConstruction();
  void setShownSketchEntities(std::vector<SketchEntityDisplay> entities);
  // The entities to draw again: all of them as the last showSketches made
  // them.
  std::vector<SketchEntityDisplay> allShownSketchEntities() const;
  // inputActivated's kinds: construction curves shown while they take
  // sketch curves.
  void followConstructionPicks(SelectFilter filter);
  // Every shown entity while the preference is on, construction curves
  // too; empty while it is off (m_sketchDisplay has them all then).
  std::vector<SketchEntityDisplay> m_sketchDisplayFull;
  // A command's active input takes sketch curves (inputActivated).
  bool m_inputTakesSketchCurves = false;
  // The sketches whose construction curves are left out, as last logged
  // ("F1 (2), F4 (1)"; UI tests).
  QString m_loggedConstructionLeftOut = QStringLiteral("none");

  // Esc that clears the selection (mitcad#5721) drops the picks not taken
  // yet: a window released whose pick the view has not made (the next
  // frame's), the clicks the view keeps for a job's end, a pick the view
  // made that is still queued to onPicked (Esc's key came first), and a
  // pick that waits for a job to end (onPicked), which would otherwise
  // bring back what Esc cleared. Esc that cancels a command drops the
  // command's likewise (mitcad#7012).
  void dropPendingPicks();
  quint64 m_escapedPicks = 0; // onPicked's waiting picks check it
  // The picks the view made that onPicked has not taken yet, queued or
  // waiting for a job's end; an OK pressed after them waits (mitcad#7012,
  // picksWaiting). pickTaken: one of them was taken or dropped.
  int m_picksWaiting = 0;
  void pickTaken();
  // The command's OK waits and was pressed before this pick (its click's
  // number, 0 for a pick made now): not the command's any more.
  bool pickAfterOk(quint64 click) const;

  // A trial version's channel (mitcad#5973, cloud/MainWindowTrial.cpp):
  // its commands through the active design window's MitCad Cloud sign-in.
  static TrialCloud trialCloud();

  // Folding (mitcad#6759, sheet/MainWindowFolding.cpp,
  // app/command-notes/folding.md): a sheet part between its flat pattern and
  // its finished shape. openFolding shows the panel under the view for the selected
  // sheet (or the design's only one) and its stage in place of the body;
  // foldingMoved draws the place the panel says, after a job that holds the
  // design. Nothing in the design changes.
  void registerFoldingCommand();
  void openFolding();
  void foldingMoved();
  // The stage at the panel's place: its points, or the whole drawing.
  // False when it closed the panel instead (the sheet is gone).
  bool drawFolding(bool whole);
  void findFoldingCollision();
  // The folding sheet's body taken out of the bodies to show, its stage
  // drawn where they had it.
  void foldBodies(std::vector<BodyDisplay>& bodies);
  // After a refresh (Undo, any change): the stage of the sheet as it is now.
  void followFolding();
  // The panel closed (`why` for the log), the body as it is back: a
  // command, a sketch or a motion study starts.
  void closeFolding(const QString& why);
  void endFolding();
  // The window's design replaced (resetCommandState).
  void dropFolding();
  QPointer<FoldingDock> m_foldingDock;
  std::shared_ptr<SheetFolding> m_folding; // while the panel is open

  // Manufacturing Check (mitcad#7292, MainWindowManufacturingCheck.cpp,
  // app/command-notes/manufacturing-check.md): its list of components and
  // findings in the command's panel, a method chosen there, and the check
  // again after a change of the design (each refresh).
  void addManufacturingCheck(CommandPanel& panel, const CommandDef& def);
  void showManufacturingCheck(const QJsonObject& answer) override;
  void chooseManufacturingMethod(const QString& component, const QString& method);
  void followManufacturingCheck();
  void endManufacturingCheck();
  QPointer<QWidget> m_manufacturingView;
  qint64 m_manufacturingRevision = -1; // the design's when it was listed last

  // Export on Save (mitcad#7241, files/MainWindowExportOnSave.cpp,
  // app/command-notes/export-on-save.md): the window that sets it, from the
  // Browser's row, its menu and Manage › Design. `writeNow`: opened from a
  // file that could not be written, which is tried again after OK while the
  // design is as it was saved.
  void editExportOnSave() override;
  void showExportOnSave(bool writeNow);
  // The design's print plates and coordinate systems File › Export offers.
  ExportPlates exportPlates() const;
  QVector<QPair<QString, QString>> exportFrames() const;
  // After a save wrote the design's file at `path` (writeFile), which was at
  // `previous` before it ("" for a first save): the files the design writes
  // on save, in the background. Not for an agent's save.
  void exportAfterSave(const QString& path, const QString& previous);
  // `write_export_on_save`'s request without the design and what is known of
  // the files; `folderWanted`: this computer has no folder for them.
  QJsonObject exportOnSaveRequest(const QString& path, const QStringList& formats, bool& folderWanted) const;
  void exportOnSaveEnded(const QString& design, const QJsonObject& answer);
  // The status bar's word of it.
  void tellExportOnSave(const QString& design, const QJsonObject& answer);
  // Replace: the files that were there before are written over, now and on
  // later saves. True when they are being written.
  bool replaceForeignExports(const QString& design, const QJsonObject& answer);
  // Closing the window waits for the files, with Skip, and says what went
  // wrong.
  void finishExportOnSave();
  // The window goes: its files are given up without waiting.
  void letExportOnSaveGo();
  // document_save's `export_on_save`: written at once, in the folders the
  // agent may write to; the answer, or {"error"}.
  QJsonObject exportSavedForAgent(bool overwrite);
  ExportOnSaveWriter* m_exportOnSave = nullptr; // from the first save that needs it
  QString m_exportFolderUnsaved;                // chosen before the design has a file
  QJsonObject m_exportOnSaveAnswer;             // the last save's
  bool m_exportOnSaveClosing = false;
  // Keyboard Shortcuts while it is open (shortcutEditor, mitcad#7828).
  QPointer<ShortcutDialog> m_shortcutEditor;
  bool m_simulateTabShown = false; // the last tab shown was one of Simulate's (ribbonTabShown)
};

} // namespace mitcad
