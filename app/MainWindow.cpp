// SPDX-License-Identifier: MIT
#include "MainWindow.hpp"
#include "WindowManager.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <functional>
#include <initializer_list>
#include <iterator>
#include <limits>
#include <map>
#include <mutex>
#include <set>
#include <utility>

#include <QAction>
#include <QAbstractSpinBox>
#include <QApplication>
#include <QCloseEvent>
#include <QCoreApplication>
#include <QDateTime>
#include <QDir>
#include <QDockWidget>
#include <QElapsedTimer>
#include <QFile>
#include <QFileDialog>
#include <QFileInfo>
#include <QGridLayout>
#include <QHBoxLayout>
#include <QImage>
#include <QJsonDocument>
#include <QKeyEvent>
#include <QLineEdit>
#include <QMargins>
#include <QLabel>
#include <QMenu>
#include <QMenuBar>
#include <QMessageBox>
#include <QPair>
#include <QPushButton>
#include <QPlainTextEdit>
#include <QRegularExpression>
#include <QResizeEvent>
#include <QScopeGuard>
#include <QScopedValueRollback>
#include <QScopeGuard>
#include <QScrollArea>
#include <QScrollBar>
#include <QSet>
#include <QSettings>
#include <QStackedWidget>
#include <QStandardPaths>
#include <QStatusBar>
#include <QTimer>
#include <QToolBar>
#include <QToolButton>
#include <QTextEdit>
#include <QUrl>
#include <QUuid>
#include <QVBoxLayout>
#include <QtLogging>

#include <AIS_AnimationCamera.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BOPTools_AlgoTools3D.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRep_Builder.hxx>
#include <Bnd_Box.hxx>
#include <IntTools_Context.hxx>
#include <BRep_Tool.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <Precision.hxx>
#include <Standard_Failure.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "AboutDialog.hpp"
#include "browser/BrowserBackground.hpp"
#include "build/FastenerClashes.hpp"
#include "browser/BrowserController.hpp"
#include "browser/ComponentColors.hpp"
#include "browser/ComponentOrigin.hpp"
#include "browser/ParameterLocations.hpp"
#include "browser/SketchPlace.hpp"
#include "browser/ConfigurationBar.hpp"
#include "browser/DesignFolds.hpp"
#include "browser/TimelineWidget.hpp"
#include "browser/FeaturePresentation.hpp"
#include "browser/FeatureStatus.hpp"
#include "browser/GroundedWarning.hpp"
#include "cam/CamMessages.hpp"
#include "cloud/AccountIndicator.hpp"
#include "cloud/CloudController.hpp"
#include "cloud/CloudPreview.hpp"
#include "cloud/PipingLibraries.hpp"
#include "commands/Commands.hpp"
#include "commands/ProfilePicks.hpp"
#include "commands/PropertiesReport.hpp"
#include "commands/SurfaceAnalysis.hpp"
#include "drawings/DrawingSheetView.hpp"
#include "drawings/DrawingSketchEditor.hpp"
#include "drawings/DrawingTools.hpp"
#include "drawings/DrawingWorkspace.hpp"
#include "files/Autosave.hpp"
#include "files/BoardInsert.hpp"
#include "files/DesignActivity.hpp"
#include "files/DesignFileWatch.hpp"
#include "files/DiskChange.hpp"
#include "files/FileFormats.hpp"
#include "files/LiveController.hpp"
#include "files/LockController.hpp"
#include "files/NewDesignMaterial.hpp"
#include "files/OwnDesignPresets.hpp"
#include "files/Print3d.hpp"
#include "files/ProjectIndicator.hpp"
#include "mcp/AgentIndicator.hpp"
#include "files/RemoteController.hpp"
#include "projects/ProjectsPanel.hpp"
#include "files/VersionDialogs.hpp"
#include "framework/AppSettings.hpp"
#include "framework/BusyMark.hpp"
#include "framework/ModelMessages.hpp"
#include "framework/SavedState.hpp"
#include "framework/OpenSteps.hpp"
#include "framework/OpeningDesign.hpp"
#include "framework/WaitCursor.hpp"
#include "framework/OpeningEdges.hpp"
#include "framework/Appearances.hpp"
#include "framework/JointHighlight.hpp"
#include "framework/AutoselectPanel.hpp"
#include "framework/BoostButton.hpp"
#include "framework/DesignTags.hpp"
#include "framework/DiscordButton.hpp"
#include "framework/Dialogs.hpp"
#include "framework/DisplayMeshes.hpp"
#include "framework/EndingStep.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/CommandKeyTexts.hpp"
#include "framework/ChromeStyle.hpp"
#include "framework/CommandSearch.hpp"
#include "framework/CommandSearchRank.hpp"
#include "framework/RecentCommandGrid.hpp"
#include "framework/CommandDockWidth.hpp"
#include "framework/CompactView.hpp"
#include "framework/MessageBandHints.hpp"
#include "framework/DebugLog.hpp"
#include "framework/FitToScreen.hpp"
#include "framework/SessionEnd.hpp"
#include "framework/FloatingLayout.hpp"
#include "framework/FloatingPanelWindow.hpp"
#include "framework/GlassCard.hpp"
#include "framework/MacToolButtonStyle.hpp"
#include "framework/MessageBand.hpp"
#include "framework/PointerNotice.hpp"
#include "framework/PlaceWatcher.hpp"
#include "view/MeasurementDrawing.hpp"
#include "framework/Icons.hpp"
#include "framework/KeyPosition.hpp"
#include "framework/Json.hpp"
#include "framework/CacheDiagnostics.hpp"
#include "framework/ModelShapes.hpp"
#include "framework/ProfileFaces.hpp"
#include "framework/ParameterField.hpp"
#include "framework/Language.hpp"
#include "framework/LengthUnits.hpp"
#include "framework/UserGuide.hpp"

// The user guide's translations (app/CMakeLists.txt, mitcad#4011); none
// when the build did not list them.
#ifndef MITCAD_GUIDE_LANGUAGES
#define MITCAD_GUIDE_LANGUAGES ""
#endif
#include "framework/ResultCache.hpp"
#include "framework/Restart.hpp"
#include "framework/QuickAccessGroup.hpp"
#include "framework/EnterRepeat.hpp"
#include "framework/MenuBarReveal.hpp"
#include "framework/MenuKeepOpen.hpp"
#include "framework/MenuSort.hpp"
#include "framework/Ribbon.hpp"
#include "framework/RibbonLabels.hpp"
#include "framework/SectionPreview.hpp"
#include "framework/SectionWorker.hpp"
#include "framework/SelectionCreate.hpp"
#include "framework/SelectionPair.hpp"
#include "framework/SharedLoop.hpp"
#include "framework/TitleBar.hpp"
#include "framework/Theme.hpp"
#include "framework/Diagnostics.hpp"
#include "framework/PaintWatch.hpp"
#include "framework/PickSearchNotes.hpp"
#include "framework/TestSync.hpp"
#include "framework/WhereUsedDialog.hpp"
#include "framework/WindowStyle.hpp"
#include "library/PartPicker.hpp"
#include "platform/GpuPreference.hpp"
#include "platform/MacChrome.hpp"
#include "platform/PresentDiagnostics.hpp"
#include "print/ImportDetailsDialog.hpp"
#include "print/MakeBodyCard.hpp"
#ifdef MITCAD_MACOS_NATIVE_UI
#include "platform/NativeMacWindow.hpp"
#include "platform/NativeForms.hpp"
#include "platform/NativeDialogs.hpp"
#endif
#include "sketch/PaletteCreateTools.hpp"
#include "flex/FlexEditController.hpp"
#include "gravity/GravityController.hpp"
#include "sketch/PreparedSketch.hpp"
#include "sketch/ShownDimensions.hpp"
#include "sketch/Sketch3dController.hpp"
#include "sketch/Sketch3dPalette.hpp"
#include "sketch/SketchEntityPick.hpp"
#include "sketch/SketchItemList.hpp"
#include "sketch/SketchPalette.hpp"
#include "sketch/SketchTool.hpp"
// Click adds to the selection in sketches (mitcad#1403).
#include "sketch/SketchPreferences.hpp"
#include "sketch/SketchSurface.hpp"
// A sketch's origin chosen on its plane (mitcad#3204).
#include "sketch/SketchOrigin.hpp"
#include "update/UpdateController.hpp"
#include "report/ReportCenter.hpp"
#include "view/Comments.hpp"
#include "view/ModeBanner.hpp"
#include "view/DenseSketch.hpp"
#include "view/EditNamedView.hpp"
#include "view/OriginPlaneNames.hpp"
#include "view/OriginPreference.hpp"
#include "view/SelectionLook.hpp"
#include "view/ConstrainedCurveLook.hpp"
#include "view/ProfileFillLook.hpp"
#include "view/ProjectedCurveWidth.hpp"
#include "view/SmallCirclesPreference.hpp"
#include "view/ComponentColorsPreference.hpp"
#include "view/ClickSelection.hpp"
#include "view/HitPoints.hpp"
#include "view/SpaceMouseController.hpp"
#include "view/ViewController.hpp"
#include "view/ViewPanes.hpp"
#include "render/RenderWorkspace.hpp"
#include "view/NavigationBar.hpp"
#include "view/ViewTessellation.hpp"
#include "tutorials/TutorialGuide.hpp"
#include "view/VersionWatermark.hpp"
#include "mitcad/geometry/datum.hpp"
#include "mitcad/io/mesh.hpp"
#include "framework/UiSizes.hpp"
#include "framework/Unfinished.hpp"
#include "framework/CommandLayout.hpp"
#include "framework/ShutdownSteps.hpp"
#include "framework/ShortcutDialog.hpp" // deleted with the window
#include "framework/ShortcutSequenceWait.hpp"
#include "framework/DisabledShortcutNotice.hpp"
#include "mcp/LogNames.hpp"

namespace mitcad {
namespace {

const QString kFileSuffix = QStringLiteral("mitcad");
// The view's hover is Preferences › Display › Hover color (hoverColor,
// mitcad#3270; the role table's by default, mitcad#1041), the selection's
// Preferences › Display › Selection color (selectionColor, mitcad#1803).
// A Fillet's or Chamfer's own faces while its picked edges are drawn where
// they were in the selection colour (mitcad#957): amber, apart from those
// lines on the light and the dark background; lighter on the timeline's
// hover.
const QColor kFeatureFacesColor = viewColor(ColorRole::FeatureFaces, false);
const QColor kFeatureFacesHoverColor = viewColor(ColorRole::FeatureFacesHover, false);
// A body's print bed face shown while a face's context menu is open
// (mitcad#731).
const QColor kPrintBedColor = printBedColor();
// Size of the planes and axes that stand for datums, mm.
constexpr double kDatumSize = MainWindow::kDefaultDatumSize;
const QStringList kOriginDatums = {QStringLiteral("xy"), QStringLiteral("xz"), QStringLiteral("yz"),
                                   QStringLiteral("x"),  QStringLiteral("y"),  QStringLiteral("z"),
                                   QStringLiteral("origin")};
// The pick places a 3D sketch's drawing tool logs for UI tests: the faces
// a point snaps onto and the body vertices a point is attached to.
constexpr SelectFilter kSketch3dSourcePlaces = SelectKind::Face | SelectKind::Vertex;
// Those of the faces a 3D sketch's Extend runs a curve to (mitcad#6979).
constexpr SelectFilter kSketch3dExtendPlaces = SelectKind::Face;

std::string utf8(const QString& text) { return text.toStdString(); }

TopoDS_Shape occtShape(const std::shared_ptr<geometry::Shape>& shape) {
  return shape ? shape->occt() : TopoDS_Shape();
}

QString pathOf(const QJsonValue& uids) {
  QStringList path;
  for (const QJsonValue& uid : uids.toArray()) {
    path << uid.toString();
  }
  return path.join(QLatin1Char('/'));
}

// The type of a construction curve's entry among the datums whose places
// are logged (showDatums, logDatumPlaces; mitcad#3075): not a datum type.
const QString kCurvePlacesType = QStringLiteral("feature_curve_places");

bool isSketchKind(SelectKind kind) {
  return kind == SelectKind::SketchCurve || kind == SelectKind::SketchPoint ||
         kind == SelectKind::SketchConstraint || kind == SelectKind::SketchDimension;
}

// A plane to sketch on: a datum plane or a planar face.
bool isSketchPlane(const SelectionItem& item) {
  return item.kind == SelectKind::Plane ||
         (item.kind == SelectKind::Face && item.geometry == QStringLiteral("plane"));
}

// What Create Sketch takes: a plane or a planar face, and for a 2D sketch
// also a cylindrical or conical face, the sketch then in the face's
// developed coordinates (mitcad#1768). A 3D sketch takes planes only.
bool isSketchSupport(const SelectionItem& item, bool spatial) {
  return isSketchPlane(item) || (!spatial && mitcad::sketch::isDevelopedFace(item));
}

QJsonValue planeOf(const SelectionItem& item) {
  if (item.kind == SelectKind::Plane) {
    return item.owner;
  }
  return QJsonObject{{QStringLiteral("face"), item.name}, {QStringLiteral("body"), item.owner}};
}

// The sketch.create fields for a plane to sketch on, with where it was
// picked: another component's face or plane is linked into the active
// component (mitcad#100). An origin plane without an occurrence is the
// active component's own; with one it was picked where the view draws the
// active component's origin, or in another component's Origin folder in
// the Browser, whose plane is linked as its other planes are
// (mitcad#3322).
QJsonObject sketchPlaneFields(const SelectionItem& item) {
  QJsonObject fields{{QStringLiteral("plane"), planeOf(item)}};
  if (item.kind == SelectKind::Face || !kOriginDatums.contains(item.owner) || !item.occurrence.isEmpty()) {
    fields.insert(QStringLiteral("occurrence"), item.occurrence);
  }
  return fields;
}

// Gives the actions of a menu and its submenus that have no menu role none.
void noGuessedMenuRoles(QMenu* menu) {
  for (QAction* action : menu->actions()) {
    if (action->menuRole() == QAction::TextHeuristicRole) {
      action->setMenuRole(QAction::NoRole);
    }
    if (action->menu() != nullptr) {
      noGuessedMenuRoles(action->menu());
    }
  }
}

// What the view draws normally while a component other than the root is
// active (mitcad#420): its occurrences, the sketch being edited and the
// origin's datums (the active component's own); the rest is drawn as
// inactive ghosts. Off while the root is active.
OcctViewer::ActiveScope activeScopeOf(const DocumentSnapshot& snapshot, const QString& editedSketch) {
  OcctViewer::ActiveScope scope;
  if (snapshot.activeComponent.isEmpty() || snapshot.activeComponent == QStringLiteral("C0")) {
    return scope;
  }
  QStringList names;
  std::function<void(const QVector<DocumentSnapshot::Occurrence>&)> visit =
      [&](const QVector<DocumentSnapshot::Occurrence>& occurrences) {
        for (const DocumentSnapshot::Occurrence& occurrence : occurrences) {
          if (occurrence.component == snapshot.activeComponent) {
            scope.occurrences << occurrence.path;
            names << occurrence.name;
          } else {
            visit(occurrence.children);
          }
        }
      };
  visit(snapshot.occurrences);
  scope.on = true;
  scope.name = names.isEmpty() ? snapshot.componentName(snapshot.activeComponent) : names.join(QStringLiteral(", "));
  scope.normal = kOriginDatums;
  if (!editedSketch.isEmpty()) {
    scope.normal << editedSketch;
  }
  return scope;
}

bool hasMeshFaces(const TopoDS_Shape& shape) {
  for (TopExp_Explorer faces(shape, TopAbs_FACE); faces.More(); faces.Next()) {
    TopLoc_Location location;
    if (BRep_Tool::Surface(TopoDS::Face(faces.Current()), location).IsNull()) {
      return true;
    }
  }
  return false;
}

// Meshes the clipped bodies as the view would (mitcad#438): together, on
// all cores, before they are shown, so that the view keeps these
// triangulations instead of meshing body after body as it draws them. The
// shapes are clips of the bodies' detached copies (clipBodies), the
// caller's alone: the faces a clip left as they were take the meshes of the
// bodies they were copied from (`donors`, only read), the others are meshed;
// mesh bodies (and their caps) are left to the view, as before.
void meshForView(const std::vector<TopoDS_Shape>& shapes, const std::vector<TopoDS_Shape>& donors) {
  // Each body by itself, as the view draws it: its deviation is its own
  // size's (io::shape_deviation, mitcad#1275), not the whole compound's.
  std::vector<TopoDS_Shape> pending;
  for (const TopoDS_Shape& shape : shapes) {
    if (!io::has_triangulation(shape) && !hasMeshFaces(shape)) {
      pending.push_back(shape);
    }
  }
  if (pending.empty()) {
    return;
  }
  try {
    for (const TopoDS_Shape& shape : pending) {
      io::reuse_triangulations(shape, donors);
    }
    io::mesh_all_in_place(pending, viewMeshOptions());
  } catch (const Standard_Failure&) {
    // The view meshes them when it draws them, as before.
  } catch (const std::exception&) {
  }
}

// The bodies a section's plane cuts (Section Analysis, Hide Above Sketch),
// `which` of `bodies`, each with its target in `targets` ({body,
// occurrence}), clipped at `plane` (design coordinates) all at once: the
// model clips them on all cores (`analysis_clips`, mitcad#438). For each of
// `which`, what is left of it: its own shape when the plane leaves it whole
// (the view keeps it drawn as it is), null when its clip failed and it is
// shown whole (logged, its error in `errors`; a crash inside OCCT is its
// error, mitcad#392). The new shapes are meshed for the view. The bodies
// are clipped as detached copies (`prepare_clips`, as a section round's):
// a clip keeps the faces it leaves as they were, and meshing it here would
// write the new faces' polygons into the bodies' own edges, which the
// background evaluation may be reading meanwhile (mitcad#1553).
std::vector<std::shared_ptr<geometry::Shape>> clipBodies(const Document& document, const QJsonValue& plane,
                                                         const QJsonArray& targets,
                                                         const std::vector<std::size_t>& which,
                                                         const std::vector<BodyDisplay>& bodies,
                                                         QStringList& errors) {
  ScopedTiming timing("section clips");
  errors = QStringList();
  for (std::size_t i = 0; i < which.size(); ++i) {
    errors << QStringLiteral("not clipped");
  }
  const auto shownWhole = [&](std::size_t i, const QString& error) {
    errors[static_cast<qsizetype>(i)] = error;
    qWarning().noquote() << QStringLiteral("Section: %1 shown whole: %2")
                                .arg(QString::fromStdString(bodies[which[i]].uid), logname::text(error));
  };
  std::vector<std::shared_ptr<geometry::Shape>> left(which.size());
  std::vector<TopoDS_Shape> clipped;
  std::vector<TopoDS_Shape> donors; // the bodies clipped, as the view shows them
  try {
    const rust::Box<ClippedBodies> results =
        document
            .prepare_clips(
                rustStr(compactJson({{QStringLiteral("plane"), plane}, {QStringLiteral("bodies"), targets}})))
            ->run();
    for (std::size_t i = 0; i < which.size() && i < results->count(); ++i) {
      const BodyDisplay& body = bodies[which[i]];
      const QString uid = QString::fromStdString(body.uid);
      const std::shared_ptr<geometry::Shape> shape = results->shape(i);
      if (!shape) {
        const rust::String error = results->error(i);
        shownWhole(i, QString::fromUtf8(error.data(), static_cast<qsizetype>(error.size())));
        continue;
      }
      // A body the test hook names fails as a clip OCCT cannot make would
      // (mitcad#1230).
      if (const QString forced = testClipFailure(uid, shape, body.shape); !forced.isEmpty()) {
        shownWhole(i, forced);
        continue;
      }
      logClipAttempts(uid, shape);
      if (!shape->occt().IsSame(body.shape->occt())) {
        clipped.push_back(shape->occt());
        donors.push_back(body.shape->occt());
      }
      left[i] = shape;
      errors[static_cast<qsizetype>(i)].clear();
    }
  } catch (const std::exception& e) {
    for (std::size_t i = 0; i < which.size(); ++i) {
      shownWhole(i, errorText(e));
    }
    return left;
  }
  timing.setDetail(QStringLiteral("%1 bodies, %2 new").arg(which.size()).arg(clipped.size()));
  meshForView(clipped, donors);
  // Only Hide Above Sketch's plane clips here; Section Analysis' never
  // does (mitcad#3086), which the UI tests check by this line.
  qDebug().noquote() << QStringLiteral("Section clips at %1 on the UI thread: %2 bodies, %3 new")
                            .arg(QString::fromUtf8(compactJson(QJsonObject{{QStringLiteral("plane"), plane}})))
                            .arg(which.size())
                            .arg(clipped.size());
  return left;
}

// A body's key in the kept clips (MainWindow::SectionState): its clip
// depends on its shape (compared apart) and its occurrence's placement.
QString sectionClipKey(const QString& uid, const QString& occurrence, const QJsonArray& transform) {
  return uid + QLatin1Char('|') + occurrence + QLatin1Char('|') +
         QString::fromUtf8(QJsonDocument(transform).toJson(QJsonDocument::Compact));
}

// The Sketch Palette in a scroll area: it keeps its rows at their size hint
// and scrolls when its place is lower, in the docked command panel and in
// the floating command card (mitcad#412, mitcad#470). Finish Sketch stays
// under the scroll area, in sight however long the palette is (mitcad#1027:
// with its Create section the palette outgrew the Docked panel at 1280 x
// 800 and Finish Sketch scrolled away), as a command panel's OK and Cancel
// stay under its inputs. `transparent`: the card's glass shows through
// (the floating layout). It never scrolls sideways (mitcad#1825).
QWidget* wrapPalette(sketch::SketchPalette* palette, bool transparent) {
  auto* scroll = new QScrollArea;
  scroll->setObjectName(QStringLiteral("sketchPaletteScroll"));
  scroll->setWidgetResizable(true);
  scroll->setFrameShape(QFrame::NoFrame);
  scroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  keepUnscrolledSideways(scroll); // mitcad#1825
  scroll->setWidget(palette);
  if (transparent) {
    scroll->setAutoFillBackground(false);
    scroll->viewport()->setAutoFillBackground(false);
    palette->setAutoFillBackground(false);
  }
  // The Auto constraint section, which shows once a drawing tool has drawn,
  // comes into view; the palette's places are logged again when it
  // scrolls, for UI tests.
  QObject::connect(palette, &sketch::SketchPalette::autoSectionShown, scroll,
                   [scroll](QWidget* section) { scroll->ensureWidgetVisible(section, 0, 0); });
  QObject::connect(scroll->verticalScrollBar(), &QScrollBar::valueChanged, palette, [scroll, palette] {
    TestSync::singleShot(0, palette, [scroll, palette] {
      if (palette->isVisible()) {
        const QScrollBar* bar = scroll->verticalScrollBar();
        qDebug().noquote() << QStringLiteral("Palette scrolled to %1 of %2 (view %3 high, palette %4)")
                                  .arg(bar->value())
                                  .arg(bar->maximum())
                                  .arg(scroll->viewport()->height())
                                  .arg(palette->height());
        palette->logPlaces();
      }
    });
  });
  // The card gets lower or higher without a scroll (the message band comes
  // or fades in the floating layout): the rows stay where they are, but
  // others are in sight now, which UI tests read from the view's line
  // before they click a row (mitcad#6078).
  QObject::connect(scroll->verticalScrollBar(), &QScrollBar::rangeChanged, palette, [palette] {
    TestSync::singleShot(0, palette, [palette] {
      if (palette->isVisible()) {
        palette->logHeadings();
        palette->logView();
      }
    });
  });
  QWidget* finish = palette->takeFinish();
  if (finish == nullptr) {
    return scroll;
  }
  auto* page = new QWidget;
  page->setObjectName(QStringLiteral("sketchPalettePage"));
  auto* column = new QVBoxLayout(page);
  column->setContentsMargins(0, 0, 0, 0);
  column->setSpacing(0);
  column->addWidget(scroll, 1);
  // At the right, inset as the palette's rows are.
  auto* row = new QHBoxLayout;
  const QMargins inset = palette->layout()->contentsMargins();
  row->setContentsMargins(inset.left(), 4, inset.right(), inset.bottom());
  row->addStretch(1);
  row->addWidget(finish);
  column->addLayout(row);
  return page;
}

// The update's host (mitcad#1890): every design's window, whichever window
// was the first; the update belongs to the application.
QList<MainWindow*> designWindows() {
  if (WindowManager* manager = WindowManager::instance()) {
    return manager->windows();
  }
  QList<MainWindow*> windows;
  for (QWidget* widget : QApplication::topLevelWidgets()) {
    if (auto* window = qobject_cast<MainWindow*>(widget)) {
      windows.append(window);
    }
  }
  return windows;
}

// Closes every design's window as Quit does, each asking to save; true
// when they all closed.
bool closeDesignWindows() {
  if (WindowManager* manager = WindowManager::instance()) {
    return manager->closeAllWindows();
  }
  QList<QPointer<MainWindow>> windows;
  for (MainWindow* window : designWindows()) {
    windows.append(window);
  }
  for (const QPointer<MainWindow>& window : windows) {
    if (!window.isNull() && !window->closeDocumentWindow()) {
      return false;
    }
  }
  return true;
}

// Calls `call` once no design's window computes anything.
void whenDesignsIdle(QObject* context, std::function<void()> call) {
  for (MainWindow* window : designWindows()) {
    if (window->modelBusy()) {
      QTimer::singleShot(200, context,
                         [context, call = std::move(call)]() mutable { whenDesignsIdle(context, std::move(call)); });
      return;
    }
  }
  call();
}

// Calls `placed` after the design's window is shown or moved under another
// parent (mitcad#2152): the 3D mouse's driver may find its native window
// then. Queued, so that the frame's own window exists by then.
class PlacementWatch final : public QObject {
public:
  PlacementWatch(QWidget* design, std::function<void()> placed) : QObject(design), m_placed(std::move(placed)) {
    design->installEventFilter(this);
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (watched == parent() && (event->type() == QEvent::Show || event->type() == QEvent::ParentChange)) {
      QTimer::singleShot(0, this, m_placed);
    }
    return false;
  }

private:
  std::function<void()> m_placed;
};

} // namespace

MainWindow::MainWindow(bool demo, QWidget* parent, bool nativeUi)
    : QMainWindow(parent), m_nativeUi(nativeUi), m_documentSession(new DocumentSession(demo, this)),
      m_mcpDocumentId(QUuid::createUuid().toString(QUuid::WithoutBraces)),
      m_viewer(new OcctViewer(this)), m_statusLabel(new QLabel(this)),
      m_rendererLabel(new QLabel(this)) {
  m_viewer->setObjectName(QStringLiteral("modelView"));
  // Swatches find the images of the built-in woods' and panels' textures
  // (mitcad#2186) and of a design's embedded ones through the model.
  setEmbeddedImageSource(this, [this](const QString& id, const QString& map) { return embeddedImage(id, map); });
  // How the origin is drawn (Preferences › Display › Origin planes,
  // mitcad#1748), and what a fit frames in a view with nothing to fit, a new
  // design's first view (mitcad#1000): the box of the origin planes as
  // showDatums draws them (MainWindowOrigin.cpp).
  applyOriginDisplay(false);
  m_documentSession->setWaitHandler([this](const QString& label, ModelJob& job, const QElapsedTimer& clock,
                                          bool& logged) { waitForJob(label, job, clock, logged); });
  // The dialogs and panels of any design window find its model by it
  // (mitcad#6114, framework/InputTurn.hpp).
  const auto designWindow = [](const QWidget* widget) -> MainWindow* {
    for (; widget != nullptr; widget = widget->parentWidget()) {
      if (const auto* window = qobject_cast<const MainWindow*>(widget)) {
        return const_cast<MainWindow*>(window);
      }
    }
    return nullptr;
  };
  windowModel().held = [designWindow](const QWidget* widget) {
    const MainWindow* window = designWindow(widget);
    return window != nullptr && window->modelHeld();
  };
  windowModel().whenIdle = [designWindow](QWidget* widget, std::function<void()> call) {
    if (MainWindow* window = designWindow(widget)) {
      window->whenIdle(widget, std::move(call));
    } else {
      call();
    }
  };
  // A read that gives way is waited for with the window's events running
  // (mitcad#3826), except inside a frame of the view.
  m_documentSession->setEventsWhileYielding([this] { return !m_viewer->isPainting(); });
  // The refresh after a roll of the timeline, read in its job (mitcad#5714).
  m_documentSession->setRefreshReads([this](const QString& command) { return rollReads(command); });
  // Section Analysis off the UI thread (mitcad#438): its rounds read only
  // what was detached from the bodies, so a job runs beside them and does
  // not stop them (mitcad#3086: a job that changes no body, as the view's
  // meshes, made every round start again). What a round brings is kept by
  // the shapes it clipped, so a body a job changed gets a round of its own,
  // and a measurement is made again when the design changed meanwhile.
  m_sectionWorker = new SectionWorker(this);
  connect(m_documentSession, &DocumentSession::busyChanged, this, [this](bool busy) {
    // The selection card's reads change nothing the view shows (mitcad#6488),
    // nor does any job that only reads: the sketch read for sketch mode
    // had the same frame drawn again as it began and as it ended, with the
    // whole sketch's highlight in it, 0.3 to 0.7 s of a dense drawing's
    // entry (mitcad#6489).
    m_viewer->setPickingSuspended(busy, m_cardReadsStarting || m_cardReadsJob != nullptr ||
                                            m_documentSession->jobOnlyReads());
    if (!busy && m_cardReadsJob != nullptr) {
      // The selection card's reads ended (mitcad#4944). The view kept a
      // click made meanwhile; once it took it (queued after this), clicks
      // during a job are dropped again outside a command.
      m_cardReadsJob = nullptr;
      QTimer::singleShot(0, this, [this] {
        if (m_cardReadsJob == nullptr && m_mode == Mode::Idle && !m_session) {
          m_viewer->setKeepsBusyClicks(false);
        }
      });
    }
    if (!busy && m_closePending) {
      m_closePending = false;
      QTimer::singleShot(0, this, [this] {
#ifdef MITCAD_MACOS_NATIVE_UI
        if (m_nativeWindow) {
          m_nativeWindow->close();
          return;
        }
#endif
        close();
      });
    }
  });
  // A click in the view while the selection card's reads hold the model
  // (mitcad#4944): they are asked to stop, and the view takes the click as
  // soon as they have (setKeepsBusyClicks), so a new pick never waits for
  // the measurement of the one before.
  connect(m_viewer, &OcctViewer::clickedAt, this, [this] {
    if (m_cardReadsJob != nullptr && m_documentSession->activeJob() == m_cardReadsJob) {
      qDebug().noquote() << QStringLiteral("Selection card reads: a click in the view asks them to stop");
      m_documentSession->cancelJob();
    }
  });
  // Preferences > Display > Small circles changed (mitcad#879): the shown
  // bodies' display meshes made again with the new choice.
  connect(&SmallCirclesNotifier::instance(), &SmallCirclesNotifier::changed, this, [this] { remeshDisplay(); });
  // Preferences > Display > Origin planes changed (mitcad#1748): the origin
  // drawn anew in every window at once.
  connect(&OriginDisplayNotifier::instance(), &OriginDisplayNotifier::changed, this,
          [this] { applyOriginDisplay(true); });
  // Preferences > Display > Selection color or Selected line width changed
  // (mitcad#1803): the selection drawn anew in every window at once.
  connect(&SelectionLookNotifier::instance(), &SelectionLookNotifier::changed, this, [this] { applySelectionLook(); });
  // Preferences > Sketch > Custom style for fully constrained curves changed
  // (mitcad#3201): the sketches' curves restyled in every window at once,
  // in sketch mode and outside it.
  connect(&ConstrainedCurveLookNotifier::instance(), &ConstrainedCurveLookNotifier::changed, this,
          [this] { m_viewer->setConstrainedCurveLook(savedConstrainedCurveLook()); });
  // Preferences > Sketch > Profile fill changed (mitcad#4496): every
  // sketch's regions refilled in every window at once, in sketch mode and
  // outside it.
  connect(&ProfileFillLookNotifier::instance(), &ProfileFillLookNotifier::changed, this,
          [this] { m_viewer->setProfileFillLook(savedProfileFillLook()); });
  // Preferences > Sketch > Projected line width changed (mitcad#4536): the
  // projected curves restyled in every window at once, in sketch mode and
  // outside it.
  connect(&ProjectedCurveWidthNotifier::instance(), &ProjectedCurveWidthNotifier::changed, this,
          [this] { m_viewer->setProjectedLineWidth(savedProjectedLineWidth()); });
  // Preferences > Display > Component colors changed (mitcad#3134): Component
  // Colors' bodies and the section caps in the new palette in every window at
  // once (the Browser and the timeline follow through BrowserController).
  connect(&ComponentColorsNotifier::instance(), &ComponentColorsNotifier::changed, this, [this] {
    m_viewer->recolorComponentBodies();
    if (!cutPlane().isNull()) {
      showBodies(); // the caps by the new palette
    }
  });
  // The view's background turned from light to dark or back: the section
  // caps take an accessible palette's values for it (mitcad#3134).
  // After the viewer's background change has finished, not inside it.
  connect(m_viewer, &OcctViewer::backgroundToneChanged, this, [this] {
    // None's are Default's (mitcad#4122): one value on both.
    const ComponentPalette palette = componentPalette();
    if (palette != ComponentPalette::Default && palette != ComponentPalette::Custom &&
        palette != ComponentPalette::None) {
      afterEventWhenReadable(*this, this, [this] {
        if (!cutPlane().isNull()) {
          showBodies();
        }
      });
    }
  });
  setAcceptDrops(true);

  // The project indicator (mitcad#89): the current project, its kind, the
  // open design's version and its remote's state (P12 remote), with the
  // project's menu.
  m_indicator = new ProjectIndicator([this](const QString& id) { trigger(id); }, this);
  // Beside it, the MitCad Cloud account (mitcad#2628): Sign In, Sign Out
  // and Turn on MitCad Cloud out of the File menu; its state follows the
  // cloud's controller (updateCloudCommands).
  m_accountIndicator = new AccountIndicator([this](const QString& id) { trigger(id); }, this);
  // Beside it, the agents connected through live MCP (mitcad#710).
  // Its menu's Outgoing connections are the chat panel's agents
  // (mitcad#1299, chatOutgoingAgents).
  m_agentIndicator = new mcp::AgentIndicator(
      {[this](const QString& id) { trigger(id); },
       [this](const QStringList& ids) {
         if (m_mcpDisconnect) {
           m_mcpDisconnect(ids);
         }
       },
       [this] { return chatOutgoingAgents(); },
       [this](const QString& id, bool offered) { offerChatAgent(id, offered); }},
      this);
  // Beside them while a macro is recorded (mitcad#2245, MainWindowScripts.cpp).
  createMacroIndicator();
  createRemote();
  createActivity();
  createLocks();
  // The level's icon before the status line's text (mitcad#1040).
  m_statusIcon = new QLabel(this);
  m_statusIcon->setObjectName(QStringLiteral("statusIcon"));
  m_statusIcon->hide();
  // The window's messages and their history (mitcad#1042): the Floating
  // message band shows them (createFloatingPanels), the Docked status bar's
  // button opens their history.
  m_messages = new MessageCenter(this);
  // Where each press was, for a warning shown at the pointer (mitcad#4510).
  installPointerOriginTracker();
  // Preferences › Display › Show hints in the message band (mitcad#4535):
  // every window follows it at once. Not in the AppKit frontend, whose
  // band is its own.
  if (!m_nativeUi) {
    m_messages->setHintsShown(savedMessageBandHints());
    connect(&MessageBandHintsNotifier::instance(), &MessageBandHintsNotifier::messageBandHintsChanged, m_messages,
            &MessageCenter::setHintsShown);
  }
  // Preferences › Display › Selection card (mitcad#4624): the lines the
  // selection card shows; every window's card follows a change at once, in
  // the Floating and the Docked layout (the same label). The values asked
  // for stay (m_idleMeasurements): only what is shown changes.
  m_cardFields = savedSelectionCardFields();
  connect(&SelectionCardFieldsNotifier::instance(), &SelectionCardFieldsNotifier::selectionCardFieldsChanged, this,
          [this] {
            m_cardFields = savedSelectionCardFields();
            qDebug().noquote() << QStringLiteral("Selection card fields: %1").arg(m_cardFields.describe());
            if (m_idleInfo != nullptr) {
              updateIdleCard();
            }
          });
  m_messageHistory = new MessageHistory(*m_messages, this);
  connect(m_messageHistory, &MessageHistory::featureChosen, this, [this](const QString& uid) {
    if (m_controller == nullptr || !m_controller->selectFeature(uid)) {
      showStatus(tr("That feature is no longer in the design."), NoticeLevel::Information);
    }
  });
  // A message's details (mitcad#4397: a send's warnings), in the import's
  // Details view, once the history's click is over.
  connect(m_messageHistory, &MessageHistory::detailsChosen, this, [this](const MessageDetails& details) {
    QTimer::singleShot(0, this, [this, details] { ImportDetailsDialog::showDetails(details, this); });
  });
  m_statusLabel->setObjectName(QStringLiteral("statusLabel")); // read by the UI tests, in either layout
  if (m_nativeUi || chromeStyle() == ChromeStyle::Floating) {
    // No status bar: the view is the central widget of createPanels(),
    // messages go to the message band over it. The labels stay as the store
    // of the texts (the log), in a widget that is never shown; the project
    // and agent indicators go to the title bar row (createPanels).
    auto* store = new QWidget(this);
    store->setObjectName(QStringLiteral("hiddenStore"));
    store->hide();
    for (QWidget* widget : std::initializer_list<QWidget*>{m_statusIcon, m_statusLabel, m_indicator,
                                                           m_accountIndicator, m_agentIndicator,
                                                           m_rendererLabel}) {
      widget->setParent(store);
    }
  } else {
    setUpViewPanes(); // the view in its area (mitcad#7663)
    setCentralWidget(m_viewPanes);
    statusBar()->addWidget(m_statusIcon);
    statusBar()->addWidget(m_statusLabel, 1);
    installStatusMessageMenu(); // mitcad#7827
    // The button of a message that has one (mitcad#1416: Open Linked
    // Design, Update), right after the message, as the Floating band has it;
    // its place logged as the band's (`Message band action <label> at x,y`).
    m_statusActionButton = new QToolButton(this);
    m_statusActionButton->setObjectName(QStringLiteral("statusActionButton"));
    m_statusActionButton->setToolButtonStyle(Qt::ToolButtonTextOnly);
    m_statusActionButton->setFocusPolicy(Qt::NoFocus);
    m_statusActionButton->hide();
    connect(m_statusActionButton, &QToolButton::clicked, this, [this] {
      const std::function<void()> run = std::exchange(m_statusButtonRun, nullptr);
      const QString label = m_statusActionButton->text();
      hideStatusActionButtons();
      if (!run) {
        return;
      }
      qDebug().noquote() << QStringLiteral("Message band action %1 pressed: %2")
                                    .arg(label, logname::text(m_statusLabel->text()));
      if (m_messages != nullptr) {
        m_messages->close(); // the band's copy of the message: answered
      }
      run();
    });
    new PlaceWatcher(m_statusActionButton, [this] { logStatusActionPlace(); });
    // A second button before it (mitcad#3617: the linked-source notice's
    // Edit in Place before Open Linked Design), the same kind of button,
    // logged the same way.
    m_statusLeadButton = new QToolButton(this);
    m_statusLeadButton->setObjectName(QStringLiteral("statusLeadActionButton"));
    m_statusLeadButton->setToolButtonStyle(Qt::ToolButtonTextOnly);
    m_statusLeadButton->setFocusPolicy(Qt::NoFocus);
    m_statusLeadButton->hide();
    connect(m_statusLeadButton, &QToolButton::clicked, this, [this] {
      const std::function<void()> run = std::exchange(m_statusLeadRun, nullptr);
      const QString label = m_statusLeadButton->text();
      hideStatusActionButtons();
      if (!run) {
        return;
      }
      qDebug().noquote() << QStringLiteral("Message band action %1 pressed: %2")
                                    .arg(label, logname::text(m_statusLabel->text()));
      if (m_messages != nullptr) {
        m_messages->close(); // the band's copy of the message: answered
      }
      run();
    });
    new PlaceWatcher(m_statusLeadButton, [this] { logStatusActionPlace(); });
    statusBar()->addWidget(m_statusLeadButton);
    statusBar()->addWidget(m_statusActionButton);
    // The message history's button (mitcad#1042), after the message.
    m_messageHistoryButton = new QToolButton(this);
    m_messageHistoryButton->setObjectName(QStringLiteral("messageHistoryButton"));
    m_messageHistoryButton->setAutoRaise(true);
    m_messageHistoryButton->setIcon(themeIcon(QStringLiteral("version-history")));
    m_messageHistoryButton->setToolTip(tr("Message history: this session's messages"));
    m_messageHistoryButton->setAccessibleName(tr("Message history"));
    m_messageHistoryButton->setFocusPolicy(Qt::NoFocus);
    connect(m_messageHistoryButton, &QToolButton::clicked, this, [this] {
      const QRect anchor(GlassCard::mapToHost(m_messageHistoryButton, QPoint(0, 0)), m_messageHistoryButton->size());
      toggleMessageHistory(anchor, m_messageHistoryButton);
    });
    new PlaceWatcher(m_messageHistoryButton, [this] {
      if (!uiPlacesLogged()) {
        return;
      }
      const QPoint at =
          GlassCard::mapToHost(m_messageHistoryButton, m_messageHistoryButton->rect().center());
      const QString line = QStringLiteral("Message history button at %1,%2").arg(at.x()).arg(at.y());
      if (line != m_loggedHistoryButton) {
        m_loggedHistoryButton = line;
        qDebug().noquote() << line;
      }
    });
    statusBar()->addPermanentWidget(m_messageHistoryButton);
    if (!floatingTopCards()) {
      // The top bar of Windows and Linux has them in either layout
      // (mitcad#2082); the Docked layout of macOS here.
      statusBar()->addPermanentWidget(m_macroIndicator);
      statusBar()->addPermanentWidget(m_indicator);
      statusBar()->addPermanentWidget(m_accountIndicator);
      statusBar()->addPermanentWidget(m_agentIndicator);
    }
    statusBar()->addPermanentWidget(m_rendererLabel);
  }
  connect(m_viewer, &OcctViewer::glInitialized, this, [this](const QString& renderer) {
    m_rendererLabel->setText(tr("OpenGL: %1").arg(renderer));
    qInfo().noquote() << "OpenGL renderer:" << renderer;
#ifdef _WIN32
    // Whether the dedicated GPU the start asked for draws the view
    // (mitcad#2874); a request that did not is not made again.
    noteWindowsGpuRenderer(renderer);
#endif
    // The debug log's header (mitcad#269): the GPU, as its driver names it.
    DebugLog::instance().setFact(QStringLiteral("Graphics"),
                                 QStringLiteral("%1, OpenGL %2").arg(renderer, m_viewer->glVersion()));
    if (m_reports != nullptr) {
      m_reports->setGraphics(renderer, m_viewer->glVersion());
    }
  });
  connect(m_viewer, &OcctViewer::glFailed, this, &MainWindow::showError);
  // The view rebuilt after a graphics driver reset (mitcad#3319).
  connect(m_viewer, &OcctViewer::glRecovered, this,
          [this](const QString& message) { showStatus(message, NoticeLevel::Information); });
  // A graphics driver reset found (mitcad#5587): every open design's
  // recovery copy at once, within the frame that found it, before
  // anything that may hang after it.
  connect(m_viewer, &OcctViewer::graphicsReset, this, &MainWindow::writeRecoveryCopiesAfterGraphicsReset,
          Qt::DirectConnection);
  // Picks arrive while the view is painting; react afterwards.
  // Queued as before; a pick that Esc's clear overtook in the event queue
  // (the key read with the window's release, before the pick reaches the
  // window) is dropped, so what Esc cleared does not come back (mitcad#5721,
  // dropPendingPicks).
  connect(
      m_viewer, &OcctViewer::picked, this,
      [this](const Selection& items, Qt::KeyboardModifiers modifiers, bool window, quint64 click) {
        if (pickAfterOk(click)) {
          return;
        }
        const quint64 escaped = m_escapedPicks;
        ++m_picksWaiting; // OK pressed meanwhile waits for it (mitcad#7012)
        QMetaObject::invokeMethod(
            this,
            [this, items, modifiers, window, click, escaped] {
              const auto taken = qScopeGuard([this] { pickTaken(); });
              if (escaped != m_escapedPicks) {
                qDebug().noquote() << QStringLiteral("Pick dropped: Esc cleared the selection before it was taken");
                return;
              }
              onPicked(items, modifiers, window, click);
            },
            Qt::QueuedConnection);
      },
      Qt::DirectConnection);
  // The command may stop its preview for the click (mitcad#7526). At once,
  // before an OK that follows the click: it draws nothing.
  connect(
      m_viewer, &OcctViewer::clickKept, this,
      [this] {
        if (m_session) {
          m_session->pickWaits();
        }
      },
      Qt::DirectConnection);
  // An OK that waited for the clicks the view kept no longer does
  // (mitcad#7012); queued, as they may be dropped inside the session's work.
  connect(
      m_viewer, &OcctViewer::suspendedClicksDropped, this,
      [this] {
        if (m_session) {
          m_session->picksTaken();
        }
      },
      Qt::QueuedConnection);
  // A window outside commands and sketch mode keeps one kind of what it
  // holds (onPicked: preferredKind), so the view names its owners kind by
  // kind and stops at the first it takes (mitcad#5721). A pick that waits
  // for a job, a command's, an annotation's and sketch mode's get every kind.
  m_viewer->setWindowKeepsOneKind([this] {
    return m_mode == Mode::Idle && !m_session && !m_annotationPick && !modelBusy();
  });
  // A drawn joint under the pointer marks its Browser row (mitcad#4351).
  connect(m_viewer, &OcctViewer::hovered, this, &MainWindow::viewHoveredJoint, Qt::QueuedConnection);
  // A construction plane under the pointer shows its normal (mitcad#6564).
  connect(m_viewer, &OcctViewer::hovered, this, &MainWindow::viewHoveredPlane, Qt::QueuedConnection);
  // The pick list's rows in words (mitcad#1703): the Browser's names.
  // The edited sketch's curves in sketch editing's words ("Line
  // (projected)", mitcad#2957), as the sketch's own pick list names them.
  m_viewer->setPickListNames([this](const SelectionItem& item) {
    const QString own = m_mode == Mode::Sketch && m_sketch != nullptr ? m_sketch->pickListWords(item) : QString();
    return own.isEmpty() ? pickListText(item, m_snapshot) : own;
  });
  // The pick places of the active input again once the cards over the view
  // have moved (the command's card laid out after its input took the
  // picks), so that none is under a card (mitcad#1086); only with
  // MITCAD_LOG_PICKS.
  if (qEnvironmentVariableIsSet("MITCAD_LOG_PICKS")) {
    // A release can end navigation on its fallback timer before a paint.
    // The viewer also guards pending input until FlushViewEvents; retry
    // after viewChanged, queued behind the actual picked signal.
    // Not during a navigation (mitcad#3481): the places move with every
    // frame of it, and its end retries (navigationFinished below).
    const auto retryPickPlaces = [this] {
      if (m_viewer->isNavigating()) return;
      if (m_pickPlacesDeferred) logPickPlaces(m_pickPlacesFilter, true);
      if (m_sketchPicksDeferred && m_mode == Mode::PickPlane) logSketchPicks();
    };
    // A camera change under a command's input (a view preset, a fit) moves
    // every place: they are logged again where they now are, so that no
    // step clicks where an item was before the camera moved. Marked at
    // once, logged by the queued retry below.
    connect(m_viewer, &OcctViewer::navigationFinished, this, [this] {
      if ((m_mode == Mode::Command || m_quickTodoOn) &&
          (m_pickPlacesFilter & (SelectKind::Face | SelectKind::Edge | SelectKind::Vertex | SelectKind::Profile))) {
        m_pickPlacesDeferred = true;
      }
    });
    connect(m_viewer, &OcctViewer::navigationFinished, this, retryPickPlaces, Qt::QueuedConnection);
    connect(m_viewer, &OcctViewer::viewChanged, this, retryPickPlaces, Qt::QueuedConnection);
    connect(m_viewer, &OcctViewer::coveredChanged, this, [this] {
      if (!(m_pickPlacesFilter & (SelectKind::Face | SelectKind::Edge | SelectKind::Vertex | SelectKind::Profile)) ||
          m_pickPlacesQueued) {
        return;
      }
      m_pickPlacesQueued = true;
      TestSync::singleShot(0, this, [this] {
        m_pickPlacesQueued = false;
        if (m_mode == Mode::Command || m_quickTodoOn) {
          logPickPlaces(m_pickPlacesFilter, true);
        }
      });
    });
    // The datums' places keep clear of the cards as they are placed
    // (mitcad#1524: the command card that shows Create Sketch's kind);
    // logged again only when they moved.
    connect(
        m_viewer, &OcctViewer::coveredChanged, this, [this] { logDatumPlaces(); }, Qt::QueuedConnection);
  }
  connect(m_viewer, &OcctViewer::contextMenuRequested, this, &MainWindow::showContextMenu,
          Qt::QueuedConnection);
  connect(m_viewer, &OcctViewer::viewChanged, this, &MainWindow::logBodyPlaces);
  // Not at each frame of a navigation (logBodyPlaces): where it ended.
  connect(m_viewer, &OcctViewer::navigationFinished, this, &MainWindow::logBodyPlaces);
  // A fit or a view preset under a command's input moves the sketches too.
  connect(m_viewer, &OcctViewer::viewChanged, this, &MainWindow::logMovedSketchEntityPlaces);
  connect(m_viewer, &OcctViewer::navigationFinished, this, &MainWindow::logMovedSketchEntityPlaces);
  // Components the joints move are dragged in the view (mitcad#55).
  setUpOccurrenceDrag();
  // Sketch selection filters and Shift's wider clicks (mitcad#217).
  setUpSelectionScope();
  // What Create Sketch waits for, over the view (mitcad#474).
  m_modeBanner = new ModeBanner(m_viewer);

  m_registry = new CommandRegistry(this);
  m_sketch = new sketch::SketchController(*this, *m_viewer, *m_registry, this);
  // The dimensions of the sketches whose rows have Show Dimensions on,
  // outside sketch mode (mitcad#1772): a double-click on one edits it.
  m_shownDimensions = new sketch::ShownDimensions(*m_viewer);
  m_shownDimensions->setEditAllowed([this] { return m_mode == Mode::Idle; });
  connect(m_shownDimensions, &sketch::ShownDimensions::editRequested, this,
          [this](const QString& sketch, const QString& dimension) { editShownDimension(sketch, dimension); });
  connect(m_sketch, &sketch::SketchController::toolChanged, this, [this] { updateIdleView(); });
  // The tool on shows checked on the ribbon and the palette (mitcad#1027).
  connect(m_sketch, &sketch::SketchController::toolChanged, this,
          [this](const QString& name) { markSketchTool(name); });
  // A block opened for an edit in place, finished, cancelled or undone
  // (mitcad#6569): its line over the view and its toolbar buttons.
  connect(m_sketch, &sketch::SketchController::changed, this, [this] { updateBlockEdit(); });
  connect(m_sketch, &sketch::SketchController::geometryDragStarted, this,
          [this] {
            m_viewer->removeSketchProfiles(m_sketch->uid());
            updateIdleView(); // selected profiles must not keep their old filled highlight
          });

  // Help > Send Feedback and the error reports (mitcad#61, mitcad#62).
  m_reports = new ReportCenter(
      *this,
      {[this] { return modelBusy() || !m_import.isNull(); },
       [this](std::function<void()> call) {
         runJob(QStringLiteral("test crash"), tr("Crashing for a test"), [call](ModelJob&) { call(); },
                JobLog::Always);
       },
       [this](const QString& message) { showHint(message); },
       // Include the design (mitcad#1795).
       [this] { return designOpen(); }, [this] { return m_filePath; },
       [this](const QJsonObject& request) { return queryObject(request); },
       // The session logs and crash dumps (mitcad#1896).
       [this] { openLogFolder(); },
       // The marker an open edit restores (mitcad#2853).
       [this] { return autosaveMarker(); },
       // Send Feedback on a Region when the screen's grab is blank
       // (mitcad#3961): the window with the 3D view's own frame in it.
       [this] { return m_viewer->isVisible() ? windowPictureWithView(true) : grab(); },
       // The file the open design was imported from (mitcad#4670).
       [this] { return m_importedFiles; }},
      this);
  // Automatic updates (mitcad#9): Help > Check for Updates and the notice,
  // one update for the application (mitcad#1890): every window shows its
  // row, and closing this window keeps a download going in the others.
  m_updates = &UpdateController::application();
  m_updates->setHost({&closeDesignWindows, [](std::function<void()> call) {
                        whenDesignsIdle(&UpdateController::application(), std::move(call));
                      }, trialCloud()});
  m_viewController =
      new ViewController(*m_viewer, *m_registry, *this, [this] { lookAtSelection(); }, this);
  m_viewController->currentSelection = [this] { return m_selection; }; // Export Turntable's axis (mitcad#2523)
  // Quick Snapshot takes the open drawing's sheet as shown (mitcad#5432).
  m_viewController->shownSheet = [this]() -> QWidget* {
    return m_drawingWorkspace != nullptr && m_drawingWorkspace->isOpen() ? m_drawingWorkspace->sheetView() : nullptr;
  };
  connectTurntableContent(); // Export Turntable's exploded views and motion studies (mitcad#3840)
  m_viewController->gridSnapChanged = [this](bool on, double step) {
    m_sketch->setGridSnap(on);
    m_sketch->setGridStep(step);
  };
  // View › Component Colors' grouping (mitcad#5523): the bodies drawn again
  // with their new palette indices (displayBodies).
  // Logged for the UI tests as the view draws them: "Component color groups
  // by occurrence: Body1 -1; Frame:1/Rail:1/Body2 1; …", each shown body by
  // its occurrence's path name and its name with its palette index (-1: the
  // root's color), sorted.
  m_viewController->componentColorGroupingChanged = [this] {
    showBodies();
    QHash<QString, QString> names; // "<body uid>|<occurrence uid path>": its name
    for (const QJsonValue& value : queryArray(QStringLiteral("instances"))) {
      const QJsonObject instance = value.toObject();
      const QString occurrence = instance.value(QStringLiteral("occurrence")).toString();
      const QString name = instance.value(QStringLiteral("name")).toString();
      names.insert(instance.value(QStringLiteral("body")).toString() + QLatin1Char('|') +
                       pathOf(instance.value(QStringLiteral("path"))),
                   occurrence.isEmpty() ? name : occurrence + QLatin1Char('/') + name);
    }
    QStringList shown;
    for (const BodyDisplay& body : m_viewer->shownBodies()) {
      const QString uid = QString::fromStdString(body.uid);
      shown << QStringLiteral("%1 %2")
                   .arg(names.value(uid + QLatin1Char('|') + QString::fromStdString(body.occurrence), uid))
                   .arg(body.componentColor);
    }
    shown.sort();
    shown.removeDuplicates();
    qDebug().noquote() << QStringLiteral("Component color groups by %1: %2")
                              .arg(componentColorGroupingId(m_viewController->settings().componentColorGrouping),
                                   shown.join(QStringLiteral("; ")));
  };
  // Preferences › Import Settings (mitcad#1889): the pins read again.
  m_viewController->settingsImported = [this](const QStringList& groups) {
    if (!groups.contains(QStringLiteral("pins"))) {
      return;
    }
    // The command layout's user layer (mitcad#1951): read again when the
    // file brought another one, once for every window (their toolbars and
    // menus follow its change).
    CommandLayoutStore::instance().reloadIfChanged();
    if (m_navigationBar != nullptr) {
      m_navigationBar->reloadPins();
    }
    if (m_ribbon != nullptr) {
      m_ribbon->reloadPins();
    }
    for (QuickAccessGroup* quick : findChildren<QuickAccessGroup*>()) {
      quick->rebuild();
    }
  };
  // Preferences › Export Settings (mitcad#3258): the Docked panels as they
  // are now.
  m_viewController->beforeSettingsExport = [this] { keepDockLayoutForExport(); };
  // The sketch palette's Snap to grid is the View menu's too.
  connect(m_sketch, &sketch::SketchController::optionsChanged, this,
          [this] { m_viewController->setSnapToGrid(m_sketch->gridSnap()); });
  // Project's new curves take the Construction (X) mode (mitcad#2786): a
  // change while it runs shows in its preview.
  connect(m_sketch, &sketch::SketchController::constructionModeChanged, this, [this] {
    if (m_session != nullptr && m_session->def().id == QStringLiteral("sketch.project_with_options")) {
      m_session->previewAgain();
    }
  });
  // The Sketch Palette's filter hides or shows the edited sketch's
  // projected geometry (mitcad#3239): its entities shown again.
  connect(m_sketch, &sketch::SketchController::projectedShownChanged, this, [this] { showSketches(); });
  // The bodies hidden, faded or as usual while a 2D sketch is edited
  // (mitcad#3236), and the fade Preferences › Sketch sets.
  connect(m_sketch, &sketch::SketchController::bodyLookChanged, this, [this] { sketchBodyLookChanged(); });
  connect(&sketch::SketchFadeNotifier::instance(), &sketch::SketchFadeNotifier::changed, this, [this] {
    if (sketchShown() && m_sketch->bodyLook() == sketch::SketchController::BodyLook::Faded) {
      sketchBodyLookChanged();
    }
  });
  // Preferences › Sketch's Hide planes while sketching (mitcad#3315): an
  // open 2D sketch shows or hides the planes at once.
  connect(&sketch::SketchPreferenceNotifier::instance(), &sketch::SketchPreferenceNotifier::hidePlanesChanged, this,
          [this](bool) {
            if (m_sketch->isActive()) {
              showDatums();
            }
          });
  // Preferences › Sketch's Show Autoselect after sketching (mitcad#3797):
  // the idle card shows or leaves out Autoselect at once.
  connect(&sketch::SketchPreferenceNotifier::instance(), &sketch::SketchPreferenceNotifier::autoselectChanged, this,
          [this](bool on) {
            m_autoselect->setActive(m_mode == Mode::Idle && on);
            qDebug().noquote() << QStringLiteral("Show Autoselect after sketching %1: Autoselect %2")
                                      .arg(on ? QStringLiteral("on") : QStringLiteral("off"),
                                           m_autoselect->available() ? QStringLiteral("shown")
                                                                     : QStringLiteral("hidden"));
            if (!modelBusy()) {
              updateIdleView();
            }
          });
  connect(m_viewer, &OcctViewer::orientationCubeMenuRequested, m_viewController,
          &ViewController::showOrientationCubeMenu, Qt::QueuedConnection);
  registerCommands();
  // The commands that run beside an open drawing have keys there too
  // (mitcad#6800).
  m_registry->noteDrawingCommands([](const CommandDef& def) { return !leavesDrawing(def); });
  // The unfinished features' commands, without --experimental (mitcad#7998).
  m_registry->withholdUnfinished();
  m_registry->createActions(this, [this](const QString& id, CommandOrigin origin) {
    // Command-click on an item of macOS' own menu bar (mitcad#7828).
    if (mac::takeCommandMenuClick() && origin != CommandOrigin::Key) {
      editShortcuts(id);
      return;
    }
    triggerBy(id, origin);
  });
  watchShortcutClicks(); // Ctrl-click on a command: its shortcut (mitcad#7828)
  syncViewPaneCommands(); // Multiple Viewports' check (mitcad#7663)
  setUpMovementLevel(); // the Mode's checks and the first level (mitcad#5279)
  syncBodyCycleActions(); // Body Cycle's step choice (mitcad#3251)
  setUpSketchToolCycleKeys(); // one variant per press (mitcad#4711)
  // A shortcut whose keys start a longer one waits a moment for the next key
  // (G, R and G, R, R, mitcad#2900; D and D, F, mitcad#6711); leaving the
  // sketch, a text field or another window or document gives the started
  // keys up.
  {
    // A disabled shortcut pressed (mitcad#3804, GitHub mitcad/Mitcad#1282):
    // the message band says which keys conflict, with Open Keyboard
    // Shortcuts on them. Installed before ShortcutSequenceWait, which then
    // sees each key first and keeps the presses it runs.
    DisabledShortcutNotice::Hooks disabledHooks;
    disabledHooks.conflicts = [this](const QKeySequence& typed, bool* longer) {
      return m_registry->disabledShortcutConflicts(typed, longer);
    };
    disabledHooks.takesKeysOf = [this](const QWidget* widget) {
      return isVisible() && widget != nullptr && GlassCard::keyboardHost(widget) == GlassCard::keyboardHost(this);
    };
    disabledHooks.notify = [this](const QKeySequence& typed, const QList<ShortcutConflict>& conflicts) {
      const unsigned context = shortcutConflictContext(conflicts, m_registry->shortcutContext());
      showActionStatus(
          disabledShortcutMessage(typed, conflicts), NoticeLevel::Warning, tr("Open Keyboard Shortcuts"),
          [this, typed, context] {
            QTimer::singleShot(0, this, [this, typed, context] { editShortcutConflicts(typed, context); });
          },
          QString(), tr("Shows the shortcuts that conflict with this key"));
    };
    auto* disabledNotice = new DisabledShortcutNotice(std::move(disabledHooks), this);
    connect(m_registry, &CommandRegistry::shortcutContextChanged, disabledNotice,
            [disabledNotice] { disabledNotice->cancel(QStringLiteral("the sketch or command changed")); });
    disabledNotice->install();
  }
  {
    ShortcutSequenceWait::Hooks hooks;
    hooks.actions = [this] {
      QList<QAction*> actions;
      for (const auto& def : m_registry->commands()) {
        if (QAction* action = m_registry->action(def->id)) actions.append(action);
      }
      return actions;
    };
    // With a drawing open, the drawing's Dimension starts on D at once also
    // when D, F is Fillet's: a command that would leave the drawing does not
    // hold it back (mitcad#6711).
    hooks.oneKeyActions = [this] {
      QList<QAction*> actions;
      const bool drawing = drawingOpen();
      for (const auto& def : m_registry->commands()) {
        if (drawing && leavesDrawing(*def)) continue;
        if (QAction* action = m_registry->action(def->id)) actions.append(action);
      }
      return actions;
    };
    hooks.takesKeysOf = [this](const QWidget* widget) {
      return isVisible() && widget != nullptr && GlassCard::keyboardHost(widget) == GlassCard::keyboardHost(this);
    };
    hooks.trigger = [this](QAction* action) { m_registry->triggerByKey(action); };
    auto* sequenceWait = new ShortcutSequenceWait(std::move(hooks), this);
    connect(m_registry, &CommandRegistry::shortcutContextChanged, sequenceWait,
            [sequenceWait] { sequenceWait->cancel(QStringLiteral("the sketch or command changed")); });
    sequenceWait->install();
  }

  // 3D mice (mitcad#951): the view moves by the device's axes (pan and
  // zoom only in sketch mode), its buttons run view commands as their
  // actions do. It starts once the saved navigation is applied, and follows
  // Preferences. While a drawing is open its sheet pans and zooms instead,
  // the 3D view keeping still, and Fit fits the sheet (mitcad#3132,
  // moveBySpaceMouse in drawings/MainWindowDrawings.cpp).
  SpaceMouseController::Hooks spaceMouseHooks;
  spaceMouseHooks.settings = [this] { return m_viewer->navigation().spaceMouse; };
  spaceMouseHooks.flat = [this] { return m_sketch->isActive(); };
  spaceMouseHooks.planar = [this] { return drawingOpen(); };
  spaceMouseHooks.rates = [this](const SpaceMouseRates& rates) {
    // Live MCP's ui_navigate gives them for its connection (mitcad#3226).
    m_viewer->setSpaceMouseConnection(m_spaceMouse != nullptr && m_spaceMouse->navigating()
                                          ? std::optional<QString>(m_mcpNavigator)
                                          : std::nullopt);
    moveBySpaceMouse(rates);
  };
  spaceMouseHooks.runCommand = [this](const QString& id) {
    if (spaceMouseCommandInDrawing(id)) {
      return;
    }
    QAction* command = m_registry->action(id);
    if (command == nullptr || !command->isEnabled()) {
      qDebug().noquote() << QStringLiteral("3D mouse: %1 is not available now").arg(id);
      return;
    }
    command->trigger();
  };
  // Mouse gestures (mitcad#3225, view/MouseGestures.hpp): in the idle
  // modeling view and the idle sketch (no command, sketch tool or 3D sketch
  // tool running), a gesture's direction runs its command as the command's
  // action does, when it is available in the context now; the guide names
  // the commands and dims the others.
  OcctViewer::MouseGestureHooks gestureHooks;
  gestureHooks.idle = [this] {
    if (m_mode == Mode::Idle) {
      return true;
    }
    return m_mode == Mode::Sketch && m_sketch->tool() == nullptr &&
           !(m_sketch3d != nullptr && m_sketch3d->toolActive());
  };
  gestureHooks.name = [this](const QString& id) {
    const CommandDef* def = m_registry->find(id);
    return def != nullptr ? def->name : QString();
  };
  gestureHooks.available = [this](const QString& id) {
    const CommandDef* def = m_registry->find(id);
    QAction* command = m_registry->action(id);
    return def != nullptr && command != nullptr && command->isEnabled() && isAvailable(*def);
  };
  m_viewer->setMouseGestureHooks(std::move(gestureHooks));
  connect(
      m_viewer, &OcctViewer::mouseGestureCommand, this,
      [this](const QString& id) {
        QAction* command = m_registry->action(id);
        if (command == nullptr || !command->isEnabled()) {
          qDebug().noquote() << QStringLiteral("Mouse gesture: %1 is not available now").arg(id);
          return;
        }
        command->trigger();
      },
      Qt::QueuedConnection);
  // Middle click accepts (mitcad#4136): a still middle click in the view is
  // the open panel's OK or Enter in the sketch tool, once the view's input
  // has ended.
  m_viewer->setMiddleClickAccepts([this] { return middleClickAccepts(); });
  connect(m_viewer, &OcctViewer::middleClickAccepted, this, &MainWindow::acceptByMiddleClick, Qt::QueuedConnection);
  // Lock Rotation (mitcad#1910): the settings it and a device's default
  // button change are saved as Preferences saves them, and its check mark
  // follows the rotation's lock in the view as it is now.
  spaceMouseHooks.change = [this](const SpaceMouseSettings& settings) {
    m_viewController->setSpaceMouseSettings(settings);
  };
  spaceMouseHooks.rotationLock = [this](bool locked) {
    if (QAction* lock = m_registry->action(spaceMouseLockRotationCommand())) {
      lock->setCheckable(true);
      lock->setChecked(locked);
    }
  };
  // Also while Preferences' 3D Mouse tab waits for a button in the active
  // window (mitcad#2678), so that the driver routes, which ask this, pass
  // its presses on to the tab.
  // And while the Dependencies window beside the view has the keyboard
  // (mitcad#6964): the 3D mouse has no click that activates the view.
  spaceMouseHooks.acceptsInput = [this] {
    return isActiveWindow() || spaceMouseButtonsCaptured() ||
           (m_controller != nullptr && m_controller->dependenciesActive());
  };
  // The wheel ignored while the cap is deflected (mitcad#1981).
  spaceMouseHooks.deflected = [this](bool deflected) { spaceMouseDeflection(deflected); };
#if defined(Q_OS_WIN)
  // The 3DxWare driver's window: the shown top-level's, which exists, never
  // made here (mitcad#2152). winId() made the design's own window native
  // when it was asked before the design sat in its frame, and the Floating
  // cards' translucent margins were painted black, as on Linux
  // (mitcad#2059). 0 until the frame is shown; windowPlaced() below then
  // lets the driver try again. The process's one connection asks the
  // active design's (mitcad#2297), and its driver session follows it when
  // another design is activated or the active one moves to another frame.
  spaceMouseHooks.nativeWindow = [this] {
    const QWidget* top = window();
    return static_cast<std::uintptr_t>(top->isVisible() ? top->internalWinId() : 0);
  };
#elif defined(Q_OS_LINUX)
  // The X11 driver's window only when it exists: winId() would create it,
  // and a design's window made native before it sits in its frame paints
  // the Floating cards' translucent margins black (mitcad#2059).
  spaceMouseHooks.nativeWindow = [this] { return static_cast<std::uintptr_t>(window()->internalWinId()); };
#endif
  // One 3D mouse connection for the process (mitcad#2297, GitHub
  // mitcad/Mitcad#587), shared by every design: its input goes to the
  // design the window manager made active, and it runs on while another
  // design that has the 3D mouse on is open.
  m_spaceMouse = new SpaceMouseController(std::move(spaceMouseHooks),
                                          SpaceMouseConnection::shared(&createSpaceMouseBackend), this);
  if (WindowManager* manager = WindowManager::instance()) {
    connect(manager, &WindowManager::activeWindowChanged, m_spaceMouse, [this](MainWindow* active) {
      if (active == this) {
        m_spaceMouse->activate();
      }
    });
  }
  new PlacementWatch(this, [this] { m_spaceMouse->windowPlaced(); });
  m_viewController->toggleSpaceMouseRotation = [this] {
    const bool locked = m_spaceMouse->toggleRotationLock();
    showStatus(locked ? tr("3D mouse rotation locked") : tr("3D mouse rotation unlocked"), NoticeLevel::Information);
  };
  connect(m_viewer, &OcctViewer::navigationChanged, m_spaceMouse, [this] { m_spaceMouse->refresh(); });
  QTimer::singleShot(0, m_spaceMouse, [this] { m_spaceMouse->refresh(); });
  // The 3D Mouse tab's Orbit center Selection (mitcad#4007): Object mode's
  // turn about the selection (MainWindowSpaceMouseOrbit.cpp).
  m_viewer->setSpaceMouseSelectionCenter([this] { return spaceMouseSelectionCenter(); });

  // Enter confirms the active command (or what a sketch tool has typed)
  // wherever the focus is; Esc cancels it, or steps back in a
  // sketch tool, or clears the selection. With nothing to confirm, Enter
  // repeats the last command (mitcad#1620) unless the focus takes Enter
  // itself: then the action is disabled, and the focus gets the key.
  m_confirmAction = new QAction(tr("OK"), this);
  m_confirmAction->setShortcuts({QKeySequence(Qt::Key_Return), QKeySequence(Qt::Key_Enter)});
  connect(m_confirmAction, &QAction::triggered, this, &MainWindow::confirm);
  addAction(m_confirmAction);
  // Repeat's own key, when a user gave it one (mitcad#2052): a widget with
  // the focus that takes Enter gets it as a key press; in the view it is
  // named in the log.
  m_repeatKeys = new RepeatKeyFilter(m_registry->action(QStringLiteral("edit.repeat")), this);
  m_focusRepeat = connect(qApp, &QApplication::focusChanged, this, [this] {
    if (m_mode == Mode::Idle) {
      updateConfirmEnabled();
    }
  });
  m_cancelAction = new QAction(tr("Cancel"), this);
  m_cancelAction->setShortcut(Qt::Key_Escape);
  connect(m_cancelAction, &QAction::triggered, this, &MainWindow::cancel);
  addAction(m_cancelAction);

  // What expression fields offer while they are typed in, and their Create
  // User Parameter (mitcad#567, mitcad#568; framework/ParameterField.hpp):
  // the design's parameters now, and a user parameter as the parameter
  // table adds one in the window's mode (runParameterCommand, mitcad#564:
  // a panel's session runs it outside its undo range and previews again; in
  // a sketch it is an undo step of the sketch).
  // The reads throw ModelBusy while a job computes the model (a field's
  // assistance timer may fire during a preview): the fields keep what they
  // read last and skip the assistance until the next change.
  setParameterSource(this, {[this] {
                              if (modelBusy()) throw ModelBusy();
                              return queryArray(QStringLiteral("parameters"));
                            },
                            [this](const QJsonObject& command, QString* error) {
                              if (runParameterCommand(command)) {
                                return true;
                              }
                              if (error != nullptr) {
                                *error = lastCancelled() ? tr("The computation was canceled.") : mitcad::modelMessage(lastError());
                              }
                              return false;
                            },
                            // The unit the window last read while a job
                            // computes: Up or Down in a panel's length field
                            // during its preview read the document here
                            // and ended the application (mitcad#1360).
                            [this] { return lengthUnit(); },
                            [this](const QJsonObject& query) {
                              if (modelBusy()) throw ModelBusy();
                              return queryObject(query);
                            },
                            [this](const QJsonObject& parameter) {
                              const ParameterEditScope scope=parameterScope();
                              return scope.holds(parameter)
                                  ? scope.holdReason(parameter.value(QStringLiteral("name")).toString()) : QString();
                            }});

  if (m_nativeUi) {
    menuBar()->setNativeMenuBar(false);
    menuBar()->hide();
  }
  hideUnavailableCloudCommands();
  createMenus();
  createRibbon();
  createPanels();
  setUpToolbarPanelHiding(); // View › Toolbar Panel (mitcad#2426, MainWindowToolbarPanel.cpp)
  setUpTimelinePanel(); // View › Panels › Timeline (mitcad#3663, browser/MainWindowTimelinePanel.cpp)
  setUpFullScreenCommand(); // View › Full Screen (mitcad#3100, MainWindowFullScreen.cpp)
  setUpSketch3d(); // 3D sketches (mitcad#1524): their palette page and Create Sketch's kind row
  setUpSketchSnapMenu(); // the Object snap menu at a sketch's point prompts (mitcad#8194)
  setUpFlexEdit(); // a selected Flex item's handles in the view (mitcad#1713)
  setUpGravity();  // gravity's marker and a Flex item let hang (mitcad#1713)
  setUpLibraryTextures(); // the library looks' textures (mitcad#4092, MainWindowLibraryTextures.cpp)
  m_controller->timeline()->setFeatureDetailsProvider([this](const QString& uid) {
    const auto* feature = m_snapshot.feature(uid);
    if (!feature) return QString();
    if (modelBusy()) return feature->shownName().toHtmlEscaped();
    // Each read of the model once (mitcad#6088): a joint's panel loads the
    // components for each of its picks and the parameters for each value.
    QString details;
    readTogether([this, feature, &uid, &details] {
      details = featurePresentation(*feature, m_snapshot, *this, *m_registry);
      // What a sketch lies on (mitcad#4296), after its component; the
      // timeline logs the details as its tooltip shows them.
      if (const SketchPlaneText plane = sketchPlaneLine(uid); !plane.text.isEmpty()) {
        details += QStringLiteral("<br>") + sketchPlaneHtml(plane);
      }
    });
    return details;
  });
  m_controller->timeline()->setReadTogether([this](const std::function<void()>& reads) { readTogether(reads); });
  // The Browser's sketch rows' tooltips and the Sketch Palette say what the
  // sketch lies on (mitcad#4296), read when asked.
  m_controller->browser()->setSketchPlaneText([this](const QString& uid) { return sketchPlaneLine(uid); });
  m_palette->setPlaneText([this](const QString& uid) { return sketchPlaneLine(uid); });
  // The Copy and Paste keys on the Browser's rows (mitcad#6585).
  m_controller->browser()->setClipboardKeys(
      [this](bool paste, bool autoRepeat) { return clipboardKey(paste, autoRepeat); });
  connect(&OriginPlaneNamesNotifier::instance(), &OriginPlaneNamesNotifier::changed, this,
          [this] { forgetSketchPlaneTexts(); }); // an origin plane's name (mitcad#3284)
  connect(m_controller->timeline(), &TimelineWidget::featuresHovered, this, [this](const QStringList& features) {
    m_timelineHover = features;
    // The places its warning (mitcad#1327) or its error (mitcad#6399)
    // names, with its tooltip.
    QJsonArray places;
    for (const QString& uid : features) {
      if (const auto* feature = m_snapshot.feature(uid)) {
        for (const QJsonValue& place : feature->places) {
          places.append(place);
        }
      }
    }
    if (!places.isEmpty() || m_noticeHoverSource == QStringLiteral("timeline")) {
      hoverNoticePlaces(QStringLiteral("timeline"), places, {});
    }
    if (!modelBusy()) updateIdleView();
  });
  // The status line's message paints its feature's notice places while
  // the pointer is over it (mitcad#1327).
  installNoticeHover();
  installBrowserCurves(); // mitcad#1978
  installFinishedConstruction(); // mitcad#5841
  installMacToolButtonStyle(this);
  if (!m_nativeUi && chromeStyle() == ChromeStyle::Docked) {
    statusBar()->insertPermanentWidget(0, m_controller->failures());
    statusBar()->insertPermanentWidget(1, m_controller->warnings());
    // Raised panels, their titles, one accent colour, the Windows 11 frame
    // (mitcad#251).
    WindowStyle::install(this);
    // The magnifier on the Browser's title row, before its float and close
    // buttons (mitcad#350: Find in Design).
    if (auto* dock = findChild<QDockWidget*>(QStringLiteral("browserDock"), Qt::FindDirectChildrenOnly)) {
      if (auto* bar = qobject_cast<PanelTitleBar*>(dock->titleBarWidget())) {
        QToolButton* find = m_controller->findButton();
        find->setIconSize(uiIconSize(14, 14));
        bar->addButton(find);
      }
    }
  }
  if (auto* titleBar = m_nativeUi ? nullptr : findChild<TitleBar*>()) {
    // Before the search field in the title bar row (the top bar of Windows
    // and Linux, both layouts: before Preferences and Help, mitcad#1990,
    // mitcad#2082).
    titleBar->setIndicator(m_indicator);
    titleBar->setAgentIndicator(m_agentIndicator);
    titleBar->setAccountIndicator(m_accountIndicator);
    titleBar->setMacroIndicator(m_macroIndicator);
  }
  // Look At, Fit, Visual Style and the grid's toggles at the bottom of the
  // view (mitcad#1086, MainWindowNavigationBar.cpp).
  createNavigationBar();
  // The version over the view's lower right (mitcad#1209).
  m_versionWatermark = new VersionWatermark(m_viewer);
  // Command Search and Recent Commands (R), which nothing shows before they
  // are asked for: once the window shows, or at their first use (mitcad#8097).
  QTimer::singleShot(0, this, [this] { makeCommandSearches(); });
  createAutosave();
  createLive();
  // MitCad Cloud projects (mitcad#1957).
  createCloud();
  // The chat panel (mitcad#947).
  createChat();
  // The Notebook's page beside the view (mitcad#8137).
  createNotebook();
  // The debug log in the project indicator (mitcad#269).
  createDebugLog();
  // A wait cursor left on is cleared once the window is idle (mitcad#268).
  createWaitCursorRecovery();
  // A dock or a toolbar shown or hidden (its close button, the window's
  // menu of its panels, View) moves the view without a resize: the layout
  // is logged again then too, once the first line is (mitcad#1451: a
  // hidden ribbon left no line of its own).
  if (!m_nativeUi) {
    for (QWidget* child : findChildren<QWidget*>(QString(), Qt::FindDirectChildrenOnly)) {
      QAction* toggle = nullptr;
      if (auto* dock = qobject_cast<QDockWidget*>(child)) {
        toggle = dock->toggleViewAction();
      } else if (auto* bar = qobject_cast<QToolBar*>(child)) {
        toggle = bar->toggleViewAction();
      }
      if (toggle != nullptr) {
        auto* dock = qobject_cast<QDockWidget*>(child);
        connect(toggle, &QAction::toggled, this, [this, dock](bool on) {
          // A floating panel's window the system hid without the panel
          // being hidden (the window manager unmapped or minimized it) and
          // showed again: Qt turns its entry off and on all the same. Not a
          // panel shown or hidden, and the window's layout is the same
          // (mitcad#4334).
          if (dock != nullptr && dock->isFloating()) {
            const char* bySystem = "mitcadHiddenBySystem";
            if (!on && !dock->isHidden()) {
              dock->setProperty(bySystem, true);
              return;
            }
            if (on && dock->property(bySystem).toBool()) {
              dock->setProperty(bySystem, false);
              return;
            }
          }
          if (m_loggedWindowSize.isValid()) {
            TestSync::singleShot(0, this, [this] { logLayout(); });
          }
        });
      }
    }
  }

#ifdef MITCAD_MACOS_NATIVE_UI
  if (m_nativeUi) {
    createNativeWindow();
  }
#endif

  recompute();
  // The untitled design at the start is a new design too (mitcad#898),
  // framed as every new design is (mitcad#1000): from the default view with
  // its origin shown (mitcad#1683, newDesignDocument shows it; mitcad#1809).
  if (!demo) {
    logNewDesignActive();
    m_viewer->frameNewDesign(newDesignWithOrigin());
  }
  // The sketching hint is the design view's (mitcad#3542): the Start page
  // shown at launch takes it away again (showSketchHint); the notice about
  // conflicting shortcuts stays.
  if (m_registry->shortcutWarnings().isEmpty()) {
    showSketchHint(tr("Create a sketch to start modeling. %1 finds commands.")
                       .arg(m_registry->shortcutHint(QStringLiteral("tools.search"))));
  } else {
    showHint(tr("Some saved keyboard shortcuts conflict and are disabled. Open Keyboard Shortcuts "
                "to repair them; commands remain available in menus."));
  }
  TestSync::singleShot(500, this, [this] { m_ribbon->logLayout(); });
  m_updates->attach(*this);
  m_remote->startUp();
  m_live->startUp();
  m_locks->startUp();
  m_cloud->startUp();
  m_reports->startUp();
  if (m_header != nullptr) {
    // The update, remote, live and edit-lock notices under the ribbon, not
    // above the title bar row, which the window's content extends under.
    for (const char* name : {"updateBar", "remoteBar", "liveBar", "lockBar", "cloudBar"}) {
      if (auto* bar = findChild<QToolBar*>(QLatin1String(name), Qt::FindDirectChildrenOnly)) {
        const bool shown = !bar->isHidden();
        removeToolBar(bar);
        m_header->layout()->addWidget(bar);
        bar->setVisible(shown);
      }
    }
  } else if (m_titleRow != nullptr && m_floating != nullptr) {
    // Windows and Linux (mitcad#425): the notices in a card of their own
    // below the toolbar panel, shown while one of them is.
    auto* notices = new QWidget;
    auto* column = new QVBoxLayout(notices);
    column->setContentsMargins(0, 0, 0, 0);
    column->setSpacing(0);
    QList<QWidget*> bars;
    for (const char* name : {"updateBar", "remoteBar", "liveBar", "lockBar", "cloudBar"}) {
      if (auto* bar = findChild<QToolBar*>(QLatin1String(name), Qt::FindDirectChildrenOnly)) {
        const bool shown = !bar->isHidden();
        removeToolBar(bar);
        column->addWidget(bar);
        bar->setVisible(shown);
        bars << bar;
      }
    }
    if (bars.isEmpty()) {
      delete notices;
    } else {
      auto* card = new GlassCard;
      card->setObjectName(QStringLiteral("noticeCard"));
      card->setContent(notices, QMargins(8, 4, 8, 4));
      m_floating->addTopRow(card, {}, bars);
    }
  }
  // The session log says whether the widgets over the view reach the
  // screen (mitcad#2031).
  watchOverlayPaints();
}

MainWindow::~MainWindow() {
  // A menu still open goes before the window's members and children: the
  // children's teardown would free it while its presenter still owns it
  // (mitcad#3341). A window closed through WindowManager released it then.
  releaseMenusOf(this, QStringLiteral("its design closed"), true);
  // Keyboard Shortcuts reads the registry, which goes before it (mitcad#7828).
  delete m_shortcutEditor.data();
  // The sketch steps' watches on the timeline and its preview card, which
  // may live in the Timeline's own window and outlive the members, go
  // before anything can hide them (mitcad#5371): a Hide reached the
  // preview's freed timer.
  releaseSketchSteps();
  // The shutdown's steps (mitcad#2275): each part that can take time, its
  // line once MitCad quits (none for a window closed while it runs on).
  const QString shutdownHandle = property("documentWindowHandle").toString();
  const auto shutdownStep = [&shutdownHandle](const char* part) {
    shutdown::step(QStringLiteral("%1: %2").arg(shutdownHandle, QString::fromLatin1(part)));
  };
  shutdownStep("component browser");
  // A simulation still running (mitcad#6426): stopped, and waited for only
  // as long as its stage takes to stop.
  shutdownStep("simulation");
  stopSimulationWork("its window goes", false);
  // A save's exports (mitcad#7241): stopped, and not waited for.
  letExportOnSaveGo();
  clearEmbeddedImageSource(this);
  // Insert › Component from Web's window (mitcad#1579) is a window of its
  // own whose imports go into this one: it ends first, its downloads' files
  // with it, and the files that waited for a command here before it, said
  // in its note and the log (mitcad#2281).
  dropArrivals(true);
  // Its sites menu too, if open (mitcad#3341): a window of its own.
  releaseMenusOf(m_componentBrowser.data(), QStringLiteral("its design closed"), true);
  delete m_componentBrowser.data();
  // No more Enter's state on focus changes while the children go.
  disconnect(m_focusRepeat);
  // The Design sketch editor on the drawing sheet (mitcad#5845) ends while
  // the window and the sheet still are.
  releaseSheetSketch();
  // A 3D sketch's tool still running (mitcad#2263): the view, the first
  // child, goes before the controller, whose filter on it turned the view's
  // last Leave into a hover on the view's and the window's freed members.
  if (m_sketch3d != nullptr) {
    m_sketch3d->detachFromView();
  }
  // A sketch still open (mitcad#6331): the same with the 2D sketch controller.
  if (m_sketch != nullptr) {
    m_sketch->detachFromView();
  }
  // The section worker's rounds end first (mitcad#438): their ends call
  // back into the window.
  shutdownStep("section worker");
  m_documentSession->setBeforeJob({});
  m_documentSession->setRefreshReads({});
  delete m_sectionWorker;
  m_sectionWorker = nullptr;
#ifdef MITCAD_MACOS_NATIVE_UI
  m_nativeForm.reset();
  m_nativeIdleForm.reset();
  m_nativeSketchFooterForm.reset();
  m_nativeWindow.reset();
  bindNativeDialogWindow(this, nullptr);
#endif
  // The Selection Filter's menu ends while the window's members still live:
  // left to the window's children, it ended after the sketch controller,
  // and handing its panel back (QWidgetAction) changed the panel's palette,
  // whose refresh asked the gone controller for the scope; an access
  // violation at the exit when the freed memory was gone (mitcad#270).
  if (m_sketchFilterAction != nullptr) {
    delete m_sketchFilterAction->menu();
  }
  m_selectionFilterPanel = nullptr;
  // The session refers to the window as its host.
  shutdownStep("command session");
  delete m_session;
  // Then its members and children: the document session (its steps:
  // DocumentSession's destructor), the autosave (AutosaveManager's), the
  // widgets with the view.
  shutdownStep("document, autosave and widgets");
}

void MainWindow::present() {
#ifdef MITCAD_MACOS_NATIVE_UI
  if (m_nativeWindow) {
    m_nativeWindow->show();
    return;
  }
#endif
  mac::prepareDocumentWindowPresentation(this, property("mitcadSeparateWindow").toBool());
  const bool shownBefore = isVisible();
  show();
  // Its frame within the screen once it is known (mitcad#1556).
  if (!shownBefore) capNewWindowToScreen(this);
  if (!shownBefore) noteWindowShown();
  mac::enableDocumentWindowTabs(this, [this](bool visible) { setDocumentVisible(visible); });
}

void MainWindow::noteWindowShown() {
  // Whether its widgets reach the screen (mitcad#2031, PaintWatch). Armed
  // here and not only in present(): a window in a document frame is shown
  // by the frame, and until mitcad#3502 that start logged no paint check.
  if (m_paintWatch != nullptr) {
    m_paintWatch->arm(QStringLiteral("after the window was shown"));
  }
  mitcad::present::watchWindow(window(), m_viewer);
  mitcad::present::checkScreen(this, QStringLiteral("after the window was shown"));
}

void MainWindow::logLayout() const {
  const auto place = [](const QWidget* widget) {
    const QRect r = widget->geometry();
    return QStringLiteral("%1,%2 %3x%4").arg(r.x()).arg(r.y()).arg(r.width()).arg(r.height());
  };
  const QSize minimum = minimumSizeHint().expandedTo(minimumSize());
  QStringList parts{QStringLiteral("window %1x%2, minimum %3x%4")
                        .arg(width())
                        .arg(height())
                        .arg(minimum.width())
                        .arg(minimum.height())};
  if (menuWidget() != nullptr && menuWidget()->isVisible()) {
    parts << QStringLiteral("menu ") + place(menuWidget());
  }
  if (centralWidget() != nullptr) {
    parts << QStringLiteral("central ") + place(centralWidget());
  }
  // The bars and docks, by name, so that the order of the children does
  // not count.
  QStringList bars;
  for (const QWidget* child : findChildren<QWidget*>(QString(), Qt::FindDirectChildrenOnly)) {
    if ((qobject_cast<const QDockWidget*>(child) != nullptr || qobject_cast<const QToolBar*>(child) != nullptr ||
         qobject_cast<const QStatusBar*>(child) != nullptr) &&
        child->isVisible()) {
      const QString name = child->objectName();
      bars << (name.isEmpty() ? QString::fromLatin1(child->metaObject()->className()) : name) + QLatin1Char(' ') +
                  place(child);
    }
  }
  bars.sort();
  parts << bars;
  m_loggedWindowSize = size();
  qDebug().noquote() << QStringLiteral("Window layout: ") + parts.join(QStringLiteral("; "));
}

QMenu* MainWindow::createPopupMenu() {
  // A lent design's window takes clicks on its tabs only (mitcad#3411): a
  // right click on its disabled content reaches the window, which offers
  // nothing.
  if (m_inPlaceBorrower) {
    return nullptr;
  }
  QMenu* menu = QMainWindow::createPopupMenu();
  if (menu == nullptr) {
    return nullptr;
  }
  QStringList entries;
  for (const QAction* entry : menu->actions()) {
    if (!entry->isSeparator() && entry->isVisible()) {
      QString text = entry->text();
      entries << text.remove(QLatin1Char('&'));
    }
  }
  // Only the hidden toggles of the notice bars and the ribbon's toolbar:
  // no menu at all rather than an empty one.
  if (entries.isEmpty()) {
    delete menu;
    return nullptr;
  }
  menu->setObjectName(QStringLiteral("windowContextMenu"));
  qDebug().noquote() << QStringLiteral("Window context menu: ") + entries.join(QStringLiteral(" | "));
  return menu;
}

void MainWindow::resizeEvent(QResizeEvent* event) {
  QMainWindow::resizeEvent(event);
  // Only after the first line (main.cpp logs it once the window shows), and
  // once the resizes in a row are done.
  if (!m_nativeUi && m_loggedWindowSize.isValid() && size() != m_loggedWindowSize) {
    TestSync::singleShot(0, this, [this] {
      if (size() != m_loggedWindowSize) {
        logLayout();
      }
    });
  }
}

// ---------------------------------------------------------------------------
// Commands

void MainWindow::registerCommands() {
  const auto action = [](const char* id, const QString& name, const char* icon,
                         CommandDef::Mode mode, std::function<void()> run) {
    CommandDef def;
    def.id = QString::fromLatin1(id);
    def.name = name;
    def.icon = QString::fromLatin1(icon);
    def.kind = CommandDef::Kind::Action;
    def.mode = mode;
    def.run = std::move(run);
    return def;
  };

  // 2D unless the kind is changed on the card while it waits for the plane
  // (mitcad#1524).
  CommandDef sketch = action("sketch.create", tr("Create Sketch"), "sketch", CommandDef::Mode::Model, [this] {
    setSketchKind(false);
    startSketch();
  });
  sketch.tooltip =
      tr("Starts a sketch on a plane, a planar face, or a cylindrical or conical face");
  // Under its button with Ribbon labels (mitcad#1936).
  sketch.shortLabel = QCoreApplication::translate("RibbonLabel", "Sketch");
  sketch.keywords = {QStringLiteral("new sketch"), QStringLiteral("draw")};
  // Alt+S, Option+S on macOS (mitcad#267): no menu has S as its mnemonic,
  // and S, Ctrl+S, Ctrl+Shift+S and Ctrl+Alt+S stay as they are.
  sketch.shortcut = QKeySequence(Qt::ALT | Qt::Key_S);

  // The SOLID tab's families (U4), in menu order: Create Sketch goes
  // into CREATE after New Component.
  registerCreateCommands(*m_registry, *this, sketch);
  // Create Sketch with 3D chosen (mitcad#1524): from the command search,
  // also on a selected plane.
  CommandDef sketch3d = action("sketch.create_3d", tr("Create 3D Sketch"), "sketch", CommandDef::Mode::Model, [this] {
    setSketchKind(true);
    startSketch();
  });
  sketch3d.tooltip = tr("Starts a 3D sketch, whose points and curves can leave its plane");
  sketch3d.keywords = {QStringLiteral("3d sketch"), QStringLiteral("spatial sketch"), QStringLiteral("route")};
  m_registry->add(sketch3d);
  // Create Sketch at Face Center (mitcad#3204): from the command search and
  // a planar face's context menu, the sketch's origin at the face's center.
  CommandDef sketchAtCenter = action("sketch.create_at_face_center", tr("Create Sketch at Face Center"), "sketch",
                                     CommandDef::Mode::Model, [this] { startSketchAtFaceCenter(); });
  sketchAtCenter.tooltip = tr("Starts a sketch on a selected planar face, its origin at the face's center");
  sketchAtCenter.keywords = {QStringLiteral("sketch origin"), QStringLiteral("face center"),
                             QStringLiteral("centered sketch")};
  m_registry->add(sketchAtCenter);
  // The 3D sketch manipulator's keys (mitcad#1661).
  registerSketch3dKeys();
  registerViewPaneCommands(); // Multiple Viewports (mitcad#7663)
  // Flex (mitcad#1713) after Envelope, in a section of its own.
  registerFlexCommands(*m_registry, *this, *this);
  // Gear (mitcad#472) ends the CREATE group, in its Machine Elements
  // submenu (mitcad#579).
  registerGearCommands(*m_registry, *this, *this);
  // Pulley (mitcad#562) after it.
  registerPulleyCommands(*m_registry, *this);
  // Bearing (mitcad#577) after Pulley.
  registerBearingCommands(*m_registry, *this);
  registerModifyCommands(*m_registry, *this, *this, [this] { return m_selection; });
  // SHEET PARTS (mitcad#210, mitcad#2602): its features with the main window's actions
  // in their sections (mitcad#1778, MainWindowSheet.cpp).
  registerSheetActions();
  // SURFACE (mitcad#455).
  registerSurfaceCommands(*m_registry, *this);
  registerAssembleCommands(*m_registry, *this);
  // Let It Hang, its panel with the direction of gravity (mitcad#1713).
  registerGravityCommands();
  registerConstructCommands(*m_registry, *this);
  registerInspectCommands(*m_registry, *this, this, [this] { return m_selection; });
  // Center of Mass, after Physical Properties (mitcad#1094).
  registerCenterOfMassCommand();
  // Add Comment after it, and the comments' View menu commands (mitcad#1119).
  registerCommentCommands();
  registerSketchCommands(*m_registry, *m_sketch);
  // Redefine Sketch Plane (mitcad#787).
  registerSketchPlaneCommands(*m_registry, *m_sketch);
  // Cycling the drawing-tool families (mitcad#4711).
  registerSketchToolCycleCommands();
  // Mirror and the patterns in a 3D sketch (mitcad#4707); its controller
  // is made after the commands.
  registerSketch3dPatternCommands(*m_registry, [this] { return m_sketch3d; });
  // Move/Copy there (mitcad#6144).
  registerSketch3dMoveCommand(*m_registry, [this] { return m_sketch3d; });
  // The 3D Curves menus' (mitcad#7918): named as the sketch tools above.
  registerSketchCurveCommands();
  // Airfoils of sketches (mitcad#6184).
  registerSketchAirfoilCommands(*m_registry, *m_sketch);
  // The BUILD tab (mitcad#375).
  registerBuildCommands(*m_registry, *this, *this, this, [this] { return documentName(); },
                        [this]() -> CloudCommunity* { return m_cloud != nullptr ? m_cloud->community() : nullptr; });
  // Its Piping only while a piping library for subscribers is at hand
  // (mitcad#7161); createCloud follows the changes.
  m_registry->setOffered(PipingLibraries::commandId(), PipingLibraries::instance().shown());
  // Edit Form (mitcad#1757): no button, a Form's double-click opens it.
  registerFormCommands();
  // The edit panel of a derived part (mitcad#1812).
  registerDerivedPartCommands(*m_registry, *this);

  CommandDef removeDef =
      action("inspect.remove_section", tr("Remove Section Analysis"), "section-analysis",
             CommandDef::Mode::Model, [this] { removeSection(); });
  removeDef.tooltip = tr("Hides the section analysis shown: the bodies whole again");
  removeDef.keywords = {QStringLiteral("section"), QStringLiteral("clip")};
  removeDef.enabled = [this] { return sectionShown(); };
  m_registry->add(removeDef);
  CommandDef flip = action("inspect.flip_section", tr("Flip Section Analysis"), "flip",
                           CommandDef::Mode::Model, [this] { flipSection(); });
  flip.tooltip = tr("Shows the other side of the section");
  flip.keywords = {QStringLiteral("section"), QStringLiteral("clip"), QStringLiteral("other side")};
  flip.enabled = [this] { return sectionShown(); };
  m_registry->add(flip);
  // ASSEMBLE (mitcad#55): after Contact Set, at the end of the menu's
  // "motion" section (mitcad#1778).
  CommandDef animate = action("assemble.animate_joint", tr("Animate Joint"), "drive-joint",
                              CommandDef::Mode::Model, [this] { animateSelectedJoint(); });
  animate.tooltip = tr("Plays a joint's free motion back and forth until stopped");
  animate.keywords = {QStringLiteral("motion"), QStringLiteral("play"), QStringLiteral("simulate")};
  animate.enabled = [this] {
    const QJsonArray joints = m_snapshot.joints.value(QStringLiteral("joints")).toArray();
    return std::any_of(joints.begin(), joints.end(), [](const QJsonValue& joint) {
      return !joint.toObject().value(QStringLiteral("motions")).toArray().isEmpty();
    });
  };
  m_registry->add(animate);
  // Motion studies (mitcad#454): the panel of the first study, else of a
  // new one (the browser's Play opens another).
  CommandDef study = action("assemble.motion_study", tr("Motion Study…"), "motion-study", CommandDef::Mode::Model,
                            [this] { openMotionStudy(QString()); });
  study.tooltip = tr("Keys joints' values along steps and plays them back");
  study.keywords = {QStringLiteral("motion"), QStringLiteral("play"), QStringLiteral("simulate"),
                    QStringLiteral("animation"), QStringLiteral("keys")};
  study.enabled = [this] {
    const QJsonArray joints = m_snapshot.joints.value(QStringLiteral("joints")).toArray();
    return !m_snapshot.motionStudies.isEmpty() ||
           std::any_of(joints.begin(), joints.end(), [](const QJsonValue& joint) {
             return !joint.toObject().value(QStringLiteral("motions")).toArray().isEmpty();
           });
  };
  m_registry->add(study);

  CommandDef finish = action("sketch.finish", tr("Finish Sketch"), "finish-sketch",
                             CommandDef::Mode::Sketch, [this] { finishSketch(); });
  finish.shortcut = QKeySequence(Qt::CTRL | Qt::Key_Return);
  m_registry->add(finish);
  // Cancel Sketch (mitcad#2225): the sketch left with every change made
  // since it was opened taken back; no shortcut, Esc never leaves a changed
  // sketch (mitcad#1623).
  CommandDef cancelSketchDef = action("sketch.cancel", tr("Cancel Sketch"), "cancel", CommandDef::Mode::Sketch,
                                      [this] { cancelSketch(); });
  cancelSketchDef.tooltip = tr("Leaves the sketch and takes back every change made since it was opened");
  // 12 px from Finish Sketch on the toolbar (mitcad#4622).
  cancelSketchDef.spacedApart = true;
  m_registry->add(cancelSketchDef);

  CommandDef undoDef =
      action("edit.undo", tr("Undo"), "undo", CommandDef::Mode::Any, [this] { undo(); });
  undoDef.shortcut = QKeySequence::Undo;
  undoDef.enabled = [this] {
    return poseStepNext(true) || query({{QStringLiteral("query"), QStringLiteral("document")}})
        .toObject()
        .value(QStringLiteral("undo"))
        .isString();
  };
  m_registry->add(undoDef);
  CommandDef redoDef =
      action("edit.redo", tr("Redo"), "redo", CommandDef::Mode::Any, [this] { redo(); });
#ifdef MITCAD_MAC_UI
  redoDef.shortcut = QKeySequence::Redo; // Shift+Cmd+Z
#else
  // Ctrl+Y (Windows' standard key) stays; Ctrl+Shift+Z (the standard key of
  // Linux desktops and macOS) works too.
  redoDef.shortcut = QKeySequence(Qt::CTRL | Qt::Key_Y);
  redoDef.alternates = {QKeySequence(Qt::CTRL | Qt::SHIFT | Qt::Key_Z)};
#endif
  redoDef.enabled = [this] {
    return poseStepNext(false) || query({{QStringLiteral("query"), QStringLiteral("document")}})
        .toObject()
        .value(QStringLiteral("redo"))
        .isString();
  };
  m_registry->add(redoDef);

  CommandDef fit = action("view.fit", tr("Fit"), "fit", CommandDef::Mode::Any, [this] { fitView(); });
#ifdef Q_OS_MACOS
  // The F keys are media keys on Mac laptops: Cmd+0 fits, F6 still does.
  fit.shortcut = QKeySequence(Qt::CTRL | Qt::Key_0);
  fit.alternates = {QKeySequence(Qt::Key_F6)};
#else
  fit.shortcut = QKeySequence(Qt::Key_F6);
#endif
  fit.keywords = {QStringLiteral("zoom all"), QStringLiteral("view")};
  fit.duringCommands = true;
  m_registry->add(fit);
  // The Make tab's Annotate group (mitcad#1049, MainWindowMake.cpp), before
  // the Annotations window that the View commands put last in it.
  registerAnnotateCommands();
  // Standard views, visual styles, the camera, the grid, the environment,
  // named views, Preferences and the shortcut overview (U5).
  m_viewController->registerCommands();
  // View › Show: origins, construction and sketches of the whole design
  // (mitcad#1287, MainWindowVisibility.cpp).
  registerViewShowCommands();
  // Import, export and the INSERT group (U6).
  registerFileCommands();
  // New Project, Save with Description, Start Version History (P12d).
  registerVersionCommands();
  // Component libraries (mitcad#64, mitcad#63).
  registerLibraryCommands();
  // The Symbol Library (mitcad#6225, symbols/MainWindowSymbols.cpp).
  registerSymbolCommands();
  // Export Timeline as Script, the macro recorder and Run Script
  // (mitcad#2245, files/MainWindowScripts.cpp).
  registerScriptCommands();
  // View › Toolbar Panel (mitcad#2426, MainWindowToolbarPanel.cpp).
  registerToolbarPanelCommands();
  // View › Panels › Timeline and Timeline in Separate Window (mitcad#3663,
  // browser/MainWindowTimelinePanel.cpp).
  registerTimelinePanelCommands();
  // Edit › Invert Selection (mitcad#2647, MainWindowInvertSelection.cpp).
  registerInvertSelection();
  // View › Full Screen (mitcad#3100, MainWindowFullScreen.cpp).
  registerFullScreenCommand();
  // View › Body Cycle (mitcad#3251, MainWindowBodyCycle.cpp).
  registerBodyCycle();
  // Unrestricted and one-kind selection filters (mitcad#3857,
  // MainWindowSelection.cpp).
  registerSelectionFilterCommands();

  CommandDef search = action("tools.search", tr("Command Search"), "search", CommandDef::Mode::Any,
                             [this] { openCommandSearch(); });
  search.shortcut = QKeySequence(Qt::Key_S);
  search.tooltip = tr("Find a command by name");
  // While a panel is open too: what runs beside it (mitcad#564: Change
  // Parameters), the rest shown disabled.
  search.duringCommands = true;
  m_registry->add(search);
  // Recent Commands (mitcad#3492): the command search's dialog with the
  // commands started last, the newest first; in a sketch the sketch's own
  // list (mitcad#4127). Ctrl+R (Cmd+R) everywhere, sketches included
  // (mitcad#4127); R too in the 3D view and over a model command's panel,
  // never while a sketch is edited (also over a sketch command's panel),
  // where R is 2-Point Rectangle. A text field that has the keyboard types
  // the letter (QLineEdit takes the ShortcutOverride of a printable key).
  CommandDef recent = action("tools.recent", tr("Recent Commands"), "recent-commands", CommandDef::Mode::Any,
                             [this] { openRecentCommands(); });
  recent.shortcut = QKeySequence(Qt::CTRL | Qt::Key_R);
  recent.shortcutContexts = AllShortcutContexts;
  recent.alternates = {QKeySequence(Qt::Key_R)};
  recent.alternateContexts = ModelShortcutContext | CommandShortcutContext | DrawingShortcutContext;
  recent.alternatesActive = [this] { return !sketchEditing(); };
  recent.tooltip = tr("List the commands you used last, the most recent first");
  recent.keywords = {QStringLiteral("recent"), QStringLiteral("history"), QStringLiteral("last used")};
  recent.duringCommands = true;
  m_registry->add(recent);
  // The timeline's search (mitcad#179); Ctrl+F (Cmd+F) where the timeline
  // or the browser has the keys, so no shortcut of its own.
  CommandDef timelineSearch = action("view.search_timeline", tr("Search Timeline"), "search", CommandDef::Mode::Any,
                                     [this] {
#ifdef MITCAD_MACOS_NATIVE_UI
                                       if (m_nativeWindow) {
                                         m_nativeWindow->showTimelineSearch();
                                         return;
                                       }
#endif
                                       // Hidden by View › Panels › Timeline
                                       // and not revealed: shown for good,
                                       // so that the menu says what shows
                                       // (mitcad#3663).
                                       if (m_timelineHidden && !timelineRevealed()) {
                                         setTimelineHiddenEverywhere(false);
                                       }
                                       m_controller->timeline()->openSearch();
                                     });
  timelineSearch.tooltip = tr("Finds features by name, type, component and status (%1)")
                               .arg(QKeySequence(QKeySequence::Find).toString(QKeySequence::NativeText));
  timelineSearch.keywords = {QStringLiteral("find"), QStringLiteral("feature"), QStringLiteral("history"),
                             QStringLiteral("failed"), QStringLiteral("warning")};
  timelineSearch.duringCommands = true;
  timelineSearch.enabled = [this] { return m_controller != nullptr; };
  m_registry->add(timelineSearch);
  // Find in Design (mitcad#350): components and bodies by name, and what
  // to do with all of them; also the magnifier on the browser's title row.
  CommandDef findInDesign = action("view.find_in_design", tr("Find in Design…"), "search", CommandDef::Mode::Any,
                                   [this] { m_controller->openFind(); });
  findInDesign.tooltip = tr("Finds components and bodies by name and acts on all of them at once");
  findInDesign.keywords = {QStringLiteral("find"), QStringLiteral("body"), QStringLiteral("component"),
                           QStringLiteral("name"), QStringLiteral("hide"), QStringLiteral("show"),
                           QStringLiteral("wildcard")};
  findInDesign.duringCommands = true;
  findInDesign.enabled = [this] { return m_controller != nullptr; };
  m_registry->add(findInDesign);
  // Property Sets (mitcad#496): the typed properties of the selected body
  // or component with its occurrence's and its definition's; the design's
  // (the root's) when nothing is selected. Also in the browser's and the
  // view's context menus.
  CommandDef propertySets =
      action("view.property_sets", tr("Property Sets…"), "property-sets", CommandDef::Mode::Model, [this] {
        PropertyTarget target{QString(), QString(), QStringLiteral("C0")};
        if (!m_selection.isEmpty()) {
          const SelectionItem& first = m_selection.first();
          if (first.kind == SelectKind::Component) {
            target = {QString(), first.occurrence, first.occurrence.isEmpty() ? first.owner : QString()};
          } else if (first.kind == SelectKind::Body || first.kind == SelectKind::Face ||
                     first.kind == SelectKind::Edge || first.kind == SelectKind::Vertex) {
            target = {first.owner, first.occurrence, QString()};
          }
        }
        m_controller->openPropertySets(target);
      });
  propertySets.tooltip = tr("Typed properties of the selected body or component and its definition");
  propertySets.keywords = {QStringLiteral("properties"), QStringLiteral("property set"), QStringLiteral("metadata"),
                           QStringLiteral("attributes"), QStringLiteral("part number"), QStringLiteral("bim")};
  propertySets.enabled = [this] { return m_controller != nullptr; };
  m_registry->add(propertySets);

  CommandDef shortcuts = action("tools.shortcuts", tr("Keyboard Shortcuts…"), "keyboard",
                                CommandDef::Mode::Any, [this] { editShortcuts(); });
  shortcuts.keywords = {QStringLiteral("keys"), QStringLiteral("hotkeys")};
  m_registry->add(shortcuts);
  registerWorkspaceCommands(); // Switch to Design, …, for a key (mitcad#7828)
  // Repeat (mitcad#2052): what Enter does outside commands and sketches
  // (mitcad#1620) as a command of its own, with no key, so that a user can
  // give it one in Keyboard Shortcuts (Space too). It follows the
  // environment shown (mitcad#4632, repeatTarget): the 3D view's last
  // command, a sketch's, an open drawing's last drawing tool; its key
  // lives in the 3D View, Sketch and Drawing contexts. Not while a panel is
  // open or a sketch or drawing tool runs, where its key keeps its meaning
  // for the widget with the focus. In no toolbar group (no Pin to Toolbar);
  // the context menus keep their own Repeat <command>.
  CommandDef repeat = action("edit.repeat", tr("Repeat"), "repeat", CommandDef::Mode::Any, [this] {
    const QKeySequence key = m_repeatKeys != nullptr ? m_repeatKeys->takeKey() : QKeySequence();
    if (const CommandDef* last = repeatTarget()) {
      repeatLastCommand(last->id, key.toString(QKeySequence::PortableText));
    }
  });
  repeat.shortcutContexts = ModelShortcutContext | SketchShortcutContext | DrawingShortcutContext;
  repeat.tooltip = tr("Starts the last command again with the settings of its last OK");
  repeat.keywords = {QStringLiteral("repeat"), QStringLiteral("last command"), QStringLiteral("repeat last command"),
                     QStringLiteral("again")};
  // The last command's own availability, read here rather than from its
  // action, whose state may be updated after this one's.
  repeat.enabled = [this] { return repeatTarget() != nullptr; };
  m_registry->add(repeat);

  // Appearances with their physically based parameters (mitcad#46): the
  // library window, which assigns nothing (the Appearance tool does,
  // mitcad#1059). In MODIFY's "look" section after the Appearance tool,
  // so registered before Edit Parameters' "parameters" (mitcad#1778).
  CommandDef appearances = action("solid.appearances", tr("Edit Appearances…"), "appearance",
                                  CommandDef::Mode::Model, [this] { m_controller->openAppearances({}); });
  appearances.tooltip = tr("Creates, edits and deletes appearances");
  // Under its button: its name is past two and a half icons (mitcad#2791).
  appearances.shortLabel = QCoreApplication::translate("RibbonLabel", "Appearances");
  appearances.keywords = {QStringLiteral("material"), QStringLiteral("colour"), QStringLiteral("color"),
                          QStringLiteral("render"), QStringLiteral("glass"), QStringLiteral("metal")};
  m_registry->add(appearances);
  // The browser and the timeline (U3).
  CommandDef parameters = action("solid.parameters", tr("Edit Parameters…"), "parameters",
                                 CommandDef::Mode::Model, [this] { openParameterTable(); });
  parameters.tooltip = tr("User and model parameters: names, expressions, units and comments");
  parameters.keywords = {QStringLiteral("parameters"), QStringLiteral("user parameter"),
                         QStringLiteral("expression"), QStringLiteral("fx"), QStringLiteral("change parameters")};
  // Also while a panel is open, which stays open (mitcad#564); not in a
  // read-only window (duringCommands alone would let it in).
  parameters.duringCommands = true;
  // And in an open 2D sketch, as SKETCH > MODIFY's (sketch.parameters):
  // the Manage tab's button and a Quick Access button of it open the same
  // table with the sketch left open (mitcad#2951).
  parameters.inSketch = true;
  parameters.enabled = [this] { return !windowReadOnly(); };
  m_registry->add(parameters);
  // Configurations (mitcad#807): the configuration table's own window
  // (Options, Rows, Rules), beside Change Parameters; its options are also
  // chosen in the browser's Configuration bar.
  CommandDef configurations = action("solid.configurations", tr("Configurations…"), "configurations",
                                     CommandDef::Mode::Model, [this] { m_controller->openConfigurations(); });
  configurations.tooltip = tr("Options, rows and rules: the design as a family of products");
  configurations.keywords = {QStringLiteral("configuration"), QStringLiteral("configuration table"),
                             QStringLiteral("option"),        QStringLiteral("variant"),
                             QStringLiteral("rows"),          QStringLiteral("rules"),
                             QStringLiteral("family")};
  configurations.enabled = [this] { return !windowReadOnly(); };
  m_registry->add(configurations);
  // SKETCH > MODIFY > Change Parameters (mitcad#564; MainWindowParameterEdits.cpp).
  registerParameterEditCommands();
  // MANAGE › Parameters › Favorite Parameters (mitcad#2203).
  registerFavoriteParametersCommands();
  // The active component's design policy (mitcad#220); the browser's
  // Design Policy... opens it for any component.
  CommandDef policy = action("assembly.policy", tr("Design Policy…"), "design-policy", CommandDef::Mode::Model,
                             [this] { m_controller->openPolicy(m_snapshot.activeComponent); });
  policy.tooltip = tr("Sets what the active component may hold and link to");
  policy.keywords = {QStringLiteral("policy"), QStringLiteral("permissions"), QStringLiteral("assembly"),
                     QStringLiteral("part"), QStringLiteral("attach"), QStringLiteral("hybrid")};
  m_registry->add(policy);
  // Reorient Design (mitcad#502): also in the root's context menu.
  CommandDef reorient = action("assembly.reorient_design", tr("Reorient Design…"), "reorient-design",
                               CommandDef::Mode::Model, [this] { m_controller->openReorient(); });
  reorient.tooltip = tr("Turns the whole design by 90, 180 or 270 degrees about an origin axis");
  reorient.keywords = {QStringLiteral("rotate"), QStringLiteral("turn"), QStringLiteral("orientation"),
                       QStringLiteral("origin plane"), QStringLiteral("up axis"), QStringLiteral("wrong plane")};
  m_registry->add(reorient);
  // Replace Component (mitcad#2640): the component selected (or the one a
  // selected body is in), in the Assemble group; also in the component's
  // context menus.
  CommandDef replaceComponent =
      action("assemble.replace_component", tr("Replace Component…"), "component", CommandDef::Mode::Model, [this] {
        QString path;
        for (const SelectionItem& item : std::as_const(m_selection)) {
          if (!item.occurrence.isEmpty()) {
            path = item.occurrence;
            break;
          }
        }
        m_controller->openReplaceComponent(path);
      });
  replaceComponent.tooltip = tr("Swaps a component for another design or component and keeps its joints");
  replaceComponent.keywords = {QStringLiteral("replace"), QStringLiteral("swap"), QStringLiteral("substitute"),
                               QStringLiteral("exchange"), QStringLiteral("new version"),
                               QStringLiteral("replace part")};
  replaceComponent.enabled = [this] { return !windowReadOnly() && !m_snapshot.occurrences.isEmpty(); };
  m_registry->add(replaceComponent);
  // Materials (mitcad#655, print/MaterialsDialog.cpp): the Make tab's
  // Materials group (mitcad#1049, the id kept), the library window; the
  // Material tool assigns (solid.material, mitcad#1059).
  CommandDef materials = action("solid.materials", tr("Edit Materials…"), "material", CommandDef::Mode::Model,
                                [this] { m_controller->openMaterial({}); });
  materials.tooltip = tr("Creates, edits, imports and deletes materials");
  materials.keywords = {QStringLiteral("material"), QStringLiteral("density"), QStringLiteral("filament"),
                        QStringLiteral("print"),    QStringLiteral("plastic"), QStringLiteral("metal"),
                        QStringLiteral("library"),  QStringLiteral("physical material"), QStringLiteral("mass"),
                        QStringLiteral("my library")};
  m_registry->add(materials);
  // The rest of the Make tab (mitcad#1049, MainWindowMake.cpp): the
  // Material tool's entry in the Materials group, the Annotate group,
  // Export Face as DXF.
  registerMakeCommands();
  // The Make tab's CNC group (mitcad#1013, cam/MainWindowCam.cpp).
  registerCamCommands();
  // Send to a manufacturing service on the CNC and Sheet Parts tabs
  // (mitcad#2043, files/MainWindowSendToService.cpp).
  registerSendToServiceCommands();
  // The Simulate workspace (mitcad#1335, mitcad#5712, simulate/MainWindowSimulate.cpp).
  registerSimulateCommands();
  // Tools › My Library… went with mitcad#1135: the Materials, Printers and
  // Processes managers (the Make tab) show My library beside the design,
  // and work on it alone when no design is open.

  // The caches of computed results (P7d).
  CommandDef diagnostics = action("help.diagnostics", tr("Diagnostics…"), "attach-diagnostics", CommandDef::Mode::Any,
                                  [this] { showDiagnostics(); });
  diagnostics.tooltip = tr("What the caches of computed results hold and do, and the program's memory");
  diagnostics.keywords = {QStringLiteral("cache"), QStringLiteral("memory"), QStringLiteral("disk"),
                          QStringLiteral("performance")};
  diagnostics.duringCommands = true;
  m_registry->add(diagnostics);
  // View › Message History (mitcad#2864): the session's messages whatever
  // the band shows, in either layout.
  CommandDef messageHistory = action("view.message_history", tr("Message History"), "version-history",
                                     CommandDef::Mode::Any, [this] { openMessageHistory(); });
  messageHistory.tooltip = tr("Shows the messages of this session, the newest first");
  messageHistory.keywords = {QStringLiteral("messages"), QStringLiteral("message log"),
                             QStringLiteral("notifications"), QStringLiteral("status")};
  messageHistory.duringCommands = true;
  m_registry->add(messageHistory);
  m_viewController->showDiagnostics = [this] { showDiagnostics(); };
  // Preferences' Layout (mitcad#419).
  m_viewController->restartRequested = [this] { restartApplication(); };
  CommandDef assistant = action("help.connect_assistant", tr("Connect AI Assistant…"), "assistant-other", CommandDef::Mode::Any,
                                [this] { showConnectAssistant(); });
  assistant.tooltip = tr("Connects a local AI assistant to the open design");
  assistant.keywords = {QStringLiteral("claude"), QStringLiteral("codex"), QStringLiteral("chatgpt"),
                        QStringLiteral("mcp"), QStringLiteral("agent"), QStringLiteral("ai")};
  assistant.duringCommands = true;
  m_registry->add(assistant);
  // Help › User Guide (mitcad#1032): docs/user-guide.md on GitHub, at the
  // release's tag (main in a development build; app/CMakeLists.txt); in the
  // interface language when the guide has that translation (mitcad#4011).
  CommandDef guide = action("help.user_guide", tr("User Guide"), "user-guide", CommandDef::Mode::Any, [] {
    const QStringList translated =
        QStringLiteral(MITCAD_GUIDE_LANGUAGES).split(QLatin1Char(','), Qt::SkipEmptyParts);
    const QString url = userGuideUrl(QStringLiteral(MITCAD_GUIDE_URL), translated, interfaceLanguage());
    qDebug().noquote() << QStringLiteral("User Guide opened: %1").arg(url);
    openExternalUrl(QUrl(url));
  });
  guide.tooltip = tr("Opens the user guide of this version in the web browser");
  guide.keywords = {QStringLiteral("help"), QStringLiteral("manual"), QStringLiteral("documentation"),
                    QStringLiteral("guide"), QStringLiteral("docs"), QStringLiteral("contents")};
  guide.duringCommands = true;
  m_registry->add(guide);
  // Help › MitCad on Discord (mitcad#2123): the project's Discord server in
  // the browser; also the top bar's Discord button (DiscordButton).
  CommandDef discord = action("help.discord", tr("MitCad on Discord"), "community", CommandDef::Mode::Any, [] {
    const QUrl url = discordUrl();
    qDebug().noquote() << QStringLiteral("Discord link opened: %1").arg(url.toString());
    openExternalUrl(url);
  });
  discord.tooltip = tr("Opens MitCad's Discord server");
  discord.keywords = {QStringLiteral("discord"), QStringLiteral("community"), QStringLiteral("server"),
                      QStringLiteral("forum"), QStringLiteral("help"), QStringLiteral("support")};
  discord.duringCommands = true;
  m_registry->add(discord);
  // Help > Check for Updates (mitcad#9).
  m_updates->registerCommands(*m_registry);
  // Help > Send Feedback (mitcad#61).
  m_reports->registerCommands(*m_registry);
  // Help > Open Log Folder (mitcad#269).
  registerDebugLogCommands();
  // The wait cursor's test hooks (mitcad#268, MITCAD_TEST_WAIT_CURSOR).
  registerWaitCursorTestCommands();
  // Insert: Image Reference and Calibrate Image Reference (mitcad#782).
  registerImageReferenceCommands();
  // Insert: Point Cloud and Move Point Cloud (mitcad#2240).
  registerPointCloudCommands();
  // View › Chat (mitcad#947).
  registerChatCommands();
  // File › Design Instructions… and Review AI Assistant Content…
  // (mitcad#5776).
  registerAgentContentCommands();
  // Help › Tutorials… and Leave Tutorial (mitcad#2012).
  registerTutorialCommands();
  // Insert › Decal (mitcad#2244).
  registerDecalCommands();
  // Assemble › Explode and Explode Step (mitcad#2113).
  registerExplodeCommands();
  // Finish Edit in Place (mitcad#2321).
  registerEditInPlaceCommands();
  // Open Linked Design on the selection (mitcad#6574).
  registerLinkedDesignCommands();
  // Surface › Construct: New Construction Set and Deactivate Construction
  // Set (mitcad#2514).
  registerConstructionSetCommands();
  // Assemble › Mode: Play, Joints and Full, and Cycle Mode (mitcad#5279).
  registerMovementCommands();
}

void MainWindow::showDiagnostics() {
  CacheDiagnosticsDialog::Host host;
  host.report = [this] {
    return query({{QStringLiteral("query"), QStringLiteral("cache")}, {QStringLiteral("disk"), true}}).toObject();
  };
  host.clearMemory = [this] {
    try {
      return command({{QStringLiteral("cmd"), QStringLiteral("clear_cache")}});
    } catch (const std::exception& e) {
      showError(errorText(e));
      return QJsonObject();
    }
  };
  host.folder = [this] { return fileDialogDirectory(); };
  // The Docked readout's renderer, in either layout (mitcad#2864).
  host.graphics = [this] { return graphicsReadout(); };
  CacheDiagnosticsDialog dialog(std::move(host), QApplication::activeModalWidget() != nullptr
                                                      ? QApplication::activeModalWidget()
                                                      : this);
  prepareModal(&dialog);
  execDialog(&dialog);
}

void MainWindow::restartApplication() {
  // Once no model job runs: a close while computing would only cancel it.
  whenIdle(this, [this] {
    qInfo() << "Restart: closing the window";
    if (!close()) {
      qInfo() << "Restart cancelled: MitCad stayed open";
      return;
    }
    // The design again in the new window, as it was saved (or left).
    QStringList extra;
    if (!m_filePath.isEmpty() && QFileInfo::exists(m_filePath)) {
      extra << QStringLiteral("--open") << m_filePath;
    }
    qInfo().noquote() << "Restart:" << scheduleRestart(extra);
    QCoreApplication::quit();
  });
}

void MainWindow::createMenus() {
  // The actions' menu texts, check marks and roles; then the menus as the
  // command layout has them (mitcad#1951, buildMenuBar).
  prepareFileMenuActions();
  prepareLibraryMenuActions();
  m_viewController->prepareMenuActions();
  buildMenuBar();
  syncViewShowChecks(); // View › Show's check marks (mitcad#1287)
  // The user's layout could not be read (mitcad#1951): the default is
  // shown, and the window says so.
  if (const QString notice = CommandLayoutStore::instance().notice(); !notice.isEmpty()) {
    QTimer::singleShot(0, this, [this, notice] { showHint(notice); });
  }
  // The menu bar follows the user's layout (moved, added, hidden,
  // imported, restored).
  connect(&CommandLayoutStore::instance(), &CommandLayoutStore::changed, this, [this] {
    buildMenuBar();
    syncViewShowChecks();
    // The Floating top bar's hidden menu bar (mitcad#1990): the refilled
    // menus' keys the window's.
    if (MenuBarReveal::instance().keepsHidden(menuBar())) {
      MenuBarReveal::keepShortcuts(menuBar());
    }
  });
  // Hidden while Preferences › Display › Show the menu bar is cleared
  // (mitcad#1620, Windows and Linux): its menus stay reachable by Alt and
  // the ☰ button (createRibbon).
  if (!m_nativeUi) {
    MenuBarReveal::instance().watch(menuBar());
  }
}

namespace {

// The menu bar's menus and submenus as the interface shows them, by their
// keys in the layout (mitcad#1951), in the contexts their texts had; empty
// for a key without one.
QString menuTitle(const QString& key) {
  static const std::pair<const char*, const char*> mainWindow[] = {
      {"FILE", QT_TRANSLATE_NOOP("mitcad::MainWindow", "&File")},
      {"EDIT", QT_TRANSLATE_NOOP("mitcad::MainWindow", "&Edit")},
      {"VIEW", QT_TRANSLATE_NOOP("mitcad::MainWindow", "&View")},
      {"TOOLS", QT_TRANSLATE_NOOP("mitcad::MainWindow", "&Tools")},
      {"WINDOW", QT_TRANSLATE_NOOP("mitcad::MainWindow", "&Window")},
      {"HELP", QT_TRANSLATE_NOOP("mitcad::MainWindow", "&Help")},
      {"PROJECT", QT_TRANSLATE_NOOP("mitcad::MainWindow", "&Project")},
      {"LIBRARIES", QT_TRANSLATE_NOOP("mitcad::MainWindow", "&Libraries")},
      {"PANELS", QT_TRANSLATE_NOOP("mitcad::MainWindow", "&Panels")},
      // Tools › Macro (mitcad#2245).
      {"MACRO", QT_TRANSLATE_NOOP("mitcad::MainWindow", "&Macro")},
      // File › Share (mitcad#2628): Publish Design, the Web Viewer. File ›
      // Project's title names the current project (updateProjectMenu).
      {"SHARE", QT_TRANSLATE_NOOP("mitcad::MainWindow", "S&hare")},
      // View › Body Cycle (mitcad#3251): Cycle Bodies, End Cycle and the
      // step choice.
      {"BODY CYCLE", QT_TRANSLATE_NOOP("mitcad::MainWindow", "Body Cycle")}};
  static const std::pair<const char*, const char*> view[] = {
      {"STANDARD VIEWS", QT_TRANSLATE_NOOP("mitcad::ViewController", "Standard Views")},
      {"CAMERA", QT_TRANSLATE_NOOP("mitcad::ViewController", "Camera")},
      {"VISUAL STYLE", QT_TRANSLATE_NOOP("mitcad::ViewController", "Visual Style")},
      {"ENVIRONMENT", QT_TRANSLATE_NOOP("mitcad::ViewController", "Environment")},
      {"SHOW", QT_TRANSLATE_NOOP("mitcad::ViewController", "Show")},
      {"GRID AND SNAPS", QT_TRANSLATE_NOOP("mitcad::ViewController", "Grid and Snaps")},
      {"NAMED VIEWS", QT_TRANSLATE_NOOP("mitcad::ViewController", "Named Views")},
      // View › Component Colors (mitcad#5523): the toggle and its groupings.
      {"COMPONENT COLORS", QT_TRANSLATE_NOOP("mitcad::ViewController", "Component Colors")}};
  const QByteArray wanted = key.toUtf8();
  for (const auto& [name, text] : mainWindow) {
    if (wanted == name) {
      return QCoreApplication::translate("mitcad::MainWindow", text);
    }
  }
  for (const auto& [name, text] : view) {
    if (wanted == name) {
      return QCoreApplication::translate("mitcad::ViewController", text);
    }
  }
  return QString();
}

} // namespace

bool hasMenuTitle(const QString& key) { return !menuTitle(key).isEmpty(); }

QString menuCaption(const QString& key) { return menuTitle(key); }

bool checkLayoutCoverage(const CommandRegistry& registry) {
  const CommandLayout& layout = CommandLayoutStore::instance().defaults();
  bool covered = !layout.tabs.empty();
  const auto problem = [&covered](const QString& text) {
    qCritical().noquote() << QStringLiteral("Layout coverage: %1").arg(text);
    covered = false;
  };
  if (layout.tabs.empty()) {
    problem(QStringLiteral("the default layout has no tabs"));
  }
  const QStringList placed = layout.placedCommands();
  for (const auto& def : registry.commands()) {
    if (!placed.contains(def->id) && !layout.unplaced.contains(def->id)) {
      problem(QStringLiteral("%1 is neither placed nor listed as on no toolbar").arg(def->id));
    }
  }
  for (const QString& id : placed + layout.unplaced) {
    const CommandDef* def = registry.find(id);
    if (def == nullptr && !layout.optional.contains(id)) {
      problem(QStringLiteral("%1 is no command").arg(id));
    } else if (def != nullptr && def->id != id) {
      problem(QStringLiteral("%1 is an old id of %2").arg(id, def->id));
    }
  }
  for (const QString& id : layout.unplaced) {
    if (placed.contains(id)) {
      problem(QStringLiteral("%1 is placed and listed as on no toolbar").arg(id));
    }
  }
  for (const LayoutTab& tab : layout.tabs) {
    if (!hasRibbonCaption(tab.key)) {
      problem(QStringLiteral("the tab %1 has no caption").arg(tab.key));
    }
  }
  for (const QString& key : layout.groupKeys()) {
    if (!hasRibbonCaption(key)) {
      problem(QStringLiteral("the group %1 has no caption").arg(key));
    }
  }
  QStringList menuKeys;
  for (const LayoutEntry& menu : layout.menus) {
    menuKeys.append(menu.id);
  }
  for (const QString& key : layout.submenuKeys()) {
    const bool menu = menuKeys.contains(key) || hasMenuTitle(key);
    if (!menu && !hasRibbonCaption(key)) {
      problem(QStringLiteral("the menu %1 has no caption").arg(key));
    }
  }
  static const QStringList extras = {QStringLiteral("solid.selection"), QStringLiteral("sketch.selection"),
                                     QStringLiteral("cut_sheet.close"), QStringLiteral("cut_sheet.export"),
                                     QStringLiteral("drafting.layers"), // mitcad#5348
                                     QStringLiteral("recent"),          QStringLiteral("panels"),
                                     QStringLiteral("window"),          QStringLiteral("about"),
                                     QStringLiteral("about_qt")};
  for (const QString& key : layout.extraKeys()) {
    if (!extras.contains(key)) {
      problem(QStringLiteral("the extra %1 is none the code provides").arg(key));
    }
  }
  // The commands' other names (mitcad#1983) name real commands.
  for (const auto& names : search::otherNames()) {
    const QString& id = names.first;
    const CommandDef* def = registry.find(id);
    if (def == nullptr || def->id != id) {
      problem(QStringLiteral("the other names of %1 are for no command").arg(id));
    }
  }
  if (covered) {
    qInfo().noquote() << QStringLiteral("Layout coverage: %1 commands placed, %2 on no toolbar")
                             .arg(placed.size())
                             .arg(layout.unplaced.size());
  }
  return covered;
}

namespace {

// A key without a title of its own shows as a ribbon name would.
QString shownMenuTitle(const QString& key) {
  const QString title = menuTitle(key);
  return title.isEmpty() ? displayName(key) : title;
}

} // namespace

namespace {

// The objects the code and the UI tests find the menus by.
QString menuObjectName(const QString& key) {
  static const std::pair<const char*, const char*> names[] = {
      {"FILE", "fileMenu"},           {"EDIT", "editMenu"},          {"VIEW", "viewMenu"},
      {"TOOLS", "toolsMenu"},         {"WINDOW", "windowMenu"},      {"HELP", "helpMenu"},
      {"PROJECT", "fileProjectMenu"}, {"LIBRARIES", "librariesMenu"}, {"SHOW", "viewShowMenu"},
      {"PANELS", "viewPanelsMenu"},     {"SHARE", "fileShareMenu"}};
  const QByteArray wanted = key.toUtf8();
  for (const auto& [name, object] : names) {
    if (wanted == name) {
      return QString::fromLatin1(object);
    }
  }
  return QStringLiteral("layoutMenu_") + key;
}

// How many of a menu's entries the layout put there: what the code
// appended after them (the View menu's panels: Browser, Timeline,
// Projects, Command, Chat) is kept when the menu is filled again.
const char* const kLayoutCount = "mitcadLayoutEntries";

} // namespace

void MainWindow::buildMenuBar() {
  const CommandLayout& layout = commandLayout();
  for (const LayoutEntry& entry : layout.menus) {
    const QString object = menuObjectName(entry.id);
    QMenu* menu = menuBar()->findChild<QMenu*>(object, Qt::FindDirectChildrenOnly);
    QList<QAction*> appended;
    const bool known = menu != nullptr;
    if (known) {
      // Filled again (the layout changed): what the code appended after the
      // layout's entries stays, at the end.
      const QList<QAction*> actions = configuredMenuActions(menu); // also when Sort menus moved them
      const int count = menu->property(kLayoutCount).toInt();
      for (int i = count; i < actions.size(); ++i) {
        appended.append(actions.at(i));
        menu->removeAction(actions.at(i));
      }
      if (m_recentMenu != nullptr && m_recentMenu->parent() == menu) {
        m_recentMenu = nullptr;
      }
      for (QMenu* submenu : menu->findChildren<QMenu*>(QString(), Qt::FindDirectChildrenOnly)) {
        submenu->deleteLater();
      }
      menu->clear();
    } else {
      menu = new QMenu(shownMenuTitle(entry.id), menuBar());
      menu->setObjectName(object);
      // Sort menus alphabetically (mitcad#7914), before the entries are
      // logged. The Window menu is filled as it opens and sorts after that
      // (WindowManager::installWindowMenu); macOS has the system's menu bar.
      if (MenuBarSettings::offered() && entry.id != QLatin1String("WINDOW")) {
        orderMenuWhenShown(menu);
      }
      // For the UI tests: the entries as the menus open (mitcad#1135: no My
      // Library… since the print managers show My library).
      if (entry.id == QLatin1String("FILE")) {
        // Print… only while there is something to print, in the Floating
        // top bar's File menu (the owner, 17.11.2026: not a greyed row
        // outside a drawing); its key and the drawing's toolbar button stay
        // (mitcad#1990). Before the menu's entries are logged.
        connect(menu, &QMenu::aboutToShow, this, [this] {
          QAction* print = m_registry->action(QStringLiteral("file.print"));
          if (m_titleRow != nullptr && print != nullptr && print->isVisible() &&
              printTarget() == PrintTarget::None) {
            print->setVisible(false);
            m_printHiddenInMenu = true;
          }
        });
        connect(menu, &QMenu::aboutToHide, this, [this] {
          if (m_printHiddenInMenu) {
            m_printHiddenInMenu = false;
            if (QAction* print = m_registry->action(QStringLiteral("file.print"))) {
              print->setVisible(true);
            }
          }
        });
        logFileMenu(menu);
      } else if (entry.id == QLatin1String("TOOLS")) {
        connect(menu, &QMenu::aboutToShow, this, [menu] {
          QStringList shown;
          for (const QAction* item : menu->actions()) {
            if (item->isSeparator() && !item->isVisible()) {
              continue; // hidden by Sort menus
            }
            shown << (item->isSeparator() ? QStringLiteral("-") : item->text().remove(QLatin1Char('&')));
          }
          qDebug().noquote() << QStringLiteral("Tools menu: %1").arg(shown.join(QStringLiteral(" | ")));
        });
      }
    }
    fillLayoutMenu(menu, entry.entries, QStringLiteral("menu/") + entry.id);
    menu->setProperty(kLayoutCount, static_cast<int>(menu->actions().size()));
    menu->addActions(appended);
    if (!known) {
      // A menu without entries is left out (the Window menu outside macOS).
      if (menu->isEmpty()) {
        delete menu;
        continue;
      }
      menuBar()->addMenu(menu);
    }
    menu->menuAction()->setVisible(!menu->isEmpty());
  }
  // On macOS Qt guesses a role for every action without one from its text
  // (a name beginning or ending with "Settings", "Options", "Setup", "About"
  // moves to the application menu): the actions with a role (Exit, About,
  // Preferences) keep it, all others get none.
  for (QAction* top : menuBar()->actions()) {
    if (top->menu() != nullptr) {
      noGuessedMenuRoles(top->menu());
    }
  }
  // The menu bar's menus show no icons on macOS, although the actions have
  // them for the ribbon, whose menus (and the context menus) keep theirs.
  // The actions are shared, so the images are hidden in the native menus,
  // not by AA_DontShowIconsInMenus or setIconVisibleInMenu, which would
  // take them from the ribbon's menus too.
  for (QAction* top : menuBar()->actions()) {
    mac::hideMenuImages(top->menu());
  }
  // MitCad Cloud's commands only while it is on (mitcad#2322).
  updateCloudCommands();
  // File › Project named after the current project (mitcad#2628).
  updateProjectMenu();
}

void MainWindow::fillLayoutMenu(QMenu* menu, const std::vector<LayoutEntry>& entries, const QString& place) {
  // A separator where the layout has one, only between entries: never at
  // the top or the bottom, never two in a row (an entry that is not there,
  // a command a build lacks, leaves none behind).
  bool separator = false;
  const auto separate = [&separator, menu] {
    if (separator && !menu->isEmpty()) {
      menu->addSeparator();
    }
    separator = false;
  };
  for (const LayoutEntry& entry : entries) {
    switch (entry.kind) {
    case LayoutEntry::Kind::Separator:
      separator = true;
      break;
    case LayoutEntry::Kind::Command: {
      const CommandDef* def = m_registry->find(entry.id);
      QAction* action = def != nullptr ? m_registry->action(def->id) : nullptr;
      if (action == nullptr) {
        if (def == nullptr && !commandLayout().optional.contains(entry.id)) {
          qInfo().noquote() << QStringLiteral("Layout: dropped %1 from %2: no such command")
                                   .arg(entry.id, place.split(QLatin1Char('/')).join(QStringLiteral(" › ")));
        }
        break;
      }
#ifdef Q_OS_MACOS
      // macOS moves Quit and Settings to the application menu: no separator
      // before them in this one.
      if (action->menuRole() == QAction::QuitRole || action->menuRole() == QAction::PreferencesRole) {
        separator = false;
      }
#endif
      separate();
      menu->addAction(action);
      break;
    }
    case LayoutEntry::Kind::Submenu: {
      auto* submenu = new QMenu(shownMenuTitle(entry.id), menu);
      submenu->setObjectName(menuObjectName(entry.id));
      if (!entry.icon.isEmpty()) {
        submenu->setIcon(themeIcon(entry.icon));
      }
      // Sort menus alphabetically: every command submenu from A to Z as it
      // opens while it is on (mitcad#7914, GitHub mitcad/Mitcad#2087), in the
      // layout's order while it is off, before its entries are logged. Visual
      // Style, as the navigation bar's drop-down, on macOS too (mitcad#3635),
      // "VIEW/VISUAL STYLE" in its log.
      if (entry.id == QLatin1String("VISUAL STYLE")) {
        orderMenuWhenShown(submenu, (place + QLatin1Char('/') + entry.id).section(QLatin1Char('/'), 1));
      } else if (MenuBarSettings::offered()) {
        orderMenuWhenShown(submenu);
      }
      fillLayoutMenu(submenu, entry.entries, place + QLatin1Char('/') + entry.id);
      if (submenu->isEmpty()) {
        delete submenu;
        break;
      }
      if (entry.id == QLatin1String("LIBRARIES")) {
        logLibraryMenu(submenu);
      }
      separate();
      menu->addMenu(submenu);
      break;
    }
    case LayoutEntry::Kind::Extra: {
      // The code's entries; the separator before them stays when they add
      // something, or when they say it stays for what their code appends.
      const qsizetype before = menu->actions().size();
      QAction* line = separator && !menu->isEmpty() ? menu->addSeparator() : nullptr;
      separator = false;
      const bool keep = addMenuExtra(menu, entry.id);
      if (line != nullptr && !keep && menu->actions().size() == before + 1) {
        menu->removeAction(line);
        delete line;
        separator = true;
      }
      break;
    }
    }
  }
}

bool MainWindow::addMenuExtra(QMenu* menu, const QString& key) {
  if (key == QLatin1String("recent")) {
    addRecentMenu(menu);
  } else if (key == QLatin1String("about") || key == QLatin1String("about_qt")) {
    // About and About Qt: on macOS Qt moves them to the application menu
    // (AboutRole, AboutQtRole); elsewhere they end the Help menu.
    const bool qt = key == QLatin1String("about_qt");
#ifdef Q_OS_MACOS
    // No separator before them in this menu (they leave it).
    if (!menu->isEmpty() && menu->actions().constLast()->isSeparator()) {
      menu->actions().constLast()->setVisible(false);
    }
#endif
    QAction* about = menu->addAction(qt ? tr("About &Qt") : tr("&About MitCad"));
    about->setMenuRole(qt ? QAction::AboutQtRole : QAction::AboutRole);
    if (qt) {
      connect(about, &QAction::triggered, this, [] { QApplication::aboutQt(); });
    } else {
      connect(about, &QAction::triggered, this, [this] { showAboutDialog(this); });
    }
  } else if (key == QLatin1String("window")) {
#ifdef MITCAD_MAC_UI
    fillWindowMenu(menu);
#endif
  } else if (key == QLatin1String("panels")) {
    // View › Panels (mitcad#1975): the panels' entries (Projects, Browser,
    // Timeline, Command, Chat) their code registered so far; the later ones
    // go before the marker after them (addPanelEntry).
    for (const auto& entry : std::as_const(m_panelEntries)) {
      if (entry.second) {
        menu->addAction(entry.second);
      }
    }
    auto* end = new QAction(menu);
    end->setObjectName(QStringLiteral("panelsEnd"));
    end->setVisible(false);
    menu->addAction(end);
    return true;
  }
  return false;
}

void MainWindow::addPanelEntry(QAction* action, int rank) {
  if (action == nullptr) {
    return;
  }
  auto at = std::find_if(m_panelEntries.begin(), m_panelEntries.end(),
                         [rank](const QPair<int, QPointer<QAction>>& entry) { return entry.first > rank; });
  at = m_panelEntries.insert(at, qMakePair(rank, QPointer<QAction>(action)));
  QMenu* panels = findChild<QMenu*>(QStringLiteral("viewPanelsMenu"));
  if (panels == nullptr) {
    return; // the menu is built later and takes it then
  }
  // Before the next entry of a higher rank that is in the menu, else at the
  // end of the panels' part.
  QAction* before = nullptr;
  for (auto next = at + 1; next != m_panelEntries.end() && before == nullptr; ++next) {
    if (next->second && panels->actions().contains(next->second.data())) {
      before = next->second;
    }
  }
  if (before == nullptr) {
    before = panels->findChild<QAction*>(QStringLiteral("panelsEnd"), Qt::FindDirectChildrenOnly);
  }
  panels->insertAction(before, action);
}

#ifdef MITCAD_MAC_UI
// The standard Window menu of macOS applications (the layout's extra
// "window").
void MainWindow::fillWindowMenu(QMenu* window) {
  QAction* minimize = window->addAction(tr("Minimize"));
  minimize->setShortcut(QKeySequence(Qt::CTRL | Qt::Key_M));
  connect(minimize, &QAction::triggered, this, [this] { showMinimized(); });
  QAction* zoom = window->addAction(tr("Zoom"));
  connect(zoom, &QAction::triggered, this, [this] {
    if (isMaximized() || isFullScreen()) {
      showNormal();
    } else {
      showMaximized();
    }
  });
  window->addSeparator();
  QAction* front = window->addAction(tr("Bring All to Front"));
  connect(front, &QAction::triggered, this, [this] {
    if (isMinimized()) {
      showNormal();
    }
    for (QWidget* top : QApplication::topLevelWidgets()) {
      if (top->isVisible() && !top->isMinimized()) {
        top->raise();
      }
    }
    raise();
    activateWindow();
  });
}
#endif

void MainWindow::createRibbon() {
  const bool floating = chromeStyle() == ChromeStyle::Floating;
  // The top bar of Windows and Linux (mitcad#1990) in both layouts
  // (mitcad#2082): the Docked layout has the Floating layout's title row and
  // toolbar panel, its panels docks instead of cards.
  const bool topBar = floatingTopCards();
  m_ribbon = new Ribbon(*m_registry,
                        floating || topBar ? Ribbon::Presentation::Mac : Ribbon::Presentation::Classic, this);

  // The SELECT group: the selection filters.
  auto* filterMenu = new QMenu(tr("Selection Filters"), this);
  filterMenu->setObjectName(QStringLiteral("selectionFiltersMenu"));
  // Quick choices (mitcad#3857, GitHub mitcad/Mitcad#1292): every kind at
  // once, or one kind alone (MainWindowSelection.cpp, chooseIdleFilter);
  // the combination of the rows below as before.
  m_filterUnrestricted = filterMenu->addAction(tr("Unrestricted"));
  m_filterUnrestricted->setObjectName(QStringLiteral("selectionFilterUnrestricted"));
  m_filterUnrestricted->setCheckable(true);
  connect(m_filterUnrestricted, &QAction::triggered, this, [this] { chooseIdleFilter(0); });
  // The filter rows, Unrestricted and Select All Filters leave the menu open
  // (mitcad#5424, Cloud report #2078): several filters ticked and unticked
  // with one opening; a row of Only closes it (one choice, done).
  setKeepsMenuOpen(m_filterUnrestricted);
  keepMenuOpenOnMarkedRows(filterMenu, this);
  QMenu* onlyMenu = filterMenu->addMenu(tr("Only"));
  onlyMenu->setObjectName(QStringLiteral("selectionFilterOnlyMenu"));
  filterMenu->addSeparator();
  connect(filterMenu, &QMenu::aboutToShow, this, [this] { syncFilterChoices(); });
  const QList<QPair<SelectFilter, QString>> filters = {
      {SelectKind::Body, tr("Bodies")},
      {SelectKind::Face, tr("Faces")},
      {SelectKind::Edge, tr("Edges")},
      {SelectKind::Vertex, tr("Vertices")},
      {SelectKind::Profile, tr("Profiles")},
      {SelectKind::SketchCurve, tr("Sketch Curves")},
      {SelectKind::SketchPoint, tr("Sketch Points")},
      {kConstructionGeometry, tr("Construction Geometry")}};
  for (const auto& entry : filters) {
    // Not a structured binding: the lambda below captures the name, which
    // C++17 allows only for plain variables.
    const SelectFilter kinds = entry.first;
    const QString name = entry.second;
    QAction* filter = filterMenu->addAction(name);
    filter->setCheckable(true);
    setKeepsMenuOpen(filter);
    // Faces win over bodies where both could be picked; bodies are off so
    // that a click on a body picks its face (faces first).
    filter->setChecked(kinds != SelectFilter(SelectKind::Body));
    connect(filter, &QAction::toggled, this, [this, name](bool on) {
      qDebug().noquote() << QStringLiteral("Selection filter %1: %2")
                                .arg(name, on ? QStringLiteral("on") : QStringLiteral("off"));
      updateIdleView();
      syncFilterChoices();
    });
    m_filterActions.insert(kinds.toInt(), filter);
    m_filterOrder.append(kinds.toInt());
    // The same kind alone (mitcad#3857).
    QAction* one = onlyMenu->addAction(name);
    one->setCheckable(true);
    connect(one, &QAction::triggered, this, [this, key = kinds.toInt()] { chooseIdleFilter(key); });
    m_filterOnlyActions.insert(kinds.toInt(), one);
  }
  filterMenu->addSeparator();
  QAction* selectAll = filterMenu->addAction(tr("Select All Filters"), this, [this] {
    for (QAction* filter : std::as_const(m_filterActions)) {
      filter->setChecked(true);
    }
  });
  setKeepsMenuOpen(selectAll);
  syncFilterChoices();
  auto* filterAction = new QAction(themeIcon(QStringLiteral("filter")), tr("Selection Filters"), this);
  filterAction->setMenu(filterMenu);
  filterAction->setToolTip(tr("What a click in the view can select"));
  // Under its icon in the Select group (mitcad#5039): the name's short
  // form, which the group's name completes (mitcad#5574: "Selection
  // Filters" was cut under the icon).
  filterAction->setProperty(kRibbonActionShortLabel, QCoreApplication::translate("RibbonLabel", "Filters"));
  auto* windowAction = new QAction(themeIcon(QStringLiteral("select")), tr("Window Selection"), this);
  windowAction->setToolTip(tr("Drag to the right: what lies inside; to the left: what it crosses"));
  windowAction->setCheckable(true);
  windowAction->setChecked(true);
  windowAction->setEnabled(false);
  auto* clearAction = new QAction(tr("Clear Selection"), this);
  connect(clearAction, &QAction::triggered, this, [this] { clearSelection(); });
  m_ribbon->addGroupExtras(QStringLiteral("solid.selection"),
                           {windowAction, filterAction, clearAction}, {filterAction});
  // Sketch mode has its own three-state filter (mitcad#217).
  QAction* sketchFilter = createSketchFilterAction();
  m_ribbon->addGroupExtras(QStringLiteral("sketch.selection"),
                           {windowAction, sketchFilter, clearAction}, {sketchFilter});
  // A cut sheet's tab (mitcad#1008).
  addDrawingRibbonExtras();
  // The Render tab's stages (mitcad#2013), its page before the tabs are made.
  createRenderWorkspace();
  m_ribbon->build();
  // Preferences › Display › Ribbon labels (mitcad#1936): every window's
  // ribbon follows a change at once.
  connect(&RibbonLabelsNotifier::instance(), &RibbonLabelsNotifier::labelsChanged, m_ribbon,
          [ribbon = m_ribbon](bool underIcons) { ribbon->setButtonLabels(underIcons); });
  // A group menu row's Change Keyboard Shortcut… (mitcad#1001).
  connect(m_ribbon, &Ribbon::shortcutRequested, this, [this](const QString& id) { editShortcuts(id); });
  // Switch to Design, … are on where the selector offers the workspace.
  connect(m_ribbon, &Ribbon::workspacesChanged, this, [this] { updateWorkspaceActions(); });
  // The Make tab's body card and Browser markers (mitcad#1049) come and go
  // with the tab.
  connect(m_ribbon, &Ribbon::tabChanged, this, [this](const QString& tab) { ribbonTabShown(tab); });
  if (m_nativeUi) {
    // AppKit presents the commands; retain only the shared filter state.
    m_ribbon->hide();
    return;
  }

  // The quick-access group (mitcad#1090): the File, Edit, View and Tools
  // menus' commands the user chose; the top bar's one left group in both
  // layouts (mitcad#2129), at the right end of the macOS Docked toolbar's
  // tab row.
  QuickAccessGroup::Hooks quickHooks;
  quickHooks.menus = [this] {
    QList<QMenu*> menus;
    for (const char* name : {"fileMenu", "editMenu", "viewMenu", "toolsMenu"}) {
      if (auto* menu = menuBar()->findChild<QMenu*>(QLatin1String(name), Qt::FindDirectChildrenOnly)) {
        menus.append(menu);
      }
    }
    return menus;
  };
  // The top bar of Windows and Linux (both layouts): the group is its one
  // left group (mitcad#2129), its ordered items kept in a list of their
  // own (QuickAccessSettings::itemsKey; the old choice migrated once).
  QuickAccessSettings::setTopBarDefaults(topBar);
  quickHooks.disabledReason = [this](const QString& id) {
    const CommandDef* def = m_registry->find(id);
    return def != nullptr ? unavailableReason(*def) : QString();
  };
  // Print in the left group only while something prints, as in the File
  // menu (mitcad#2129).
  quickHooks.hiddenReason = [this](const QString& id) {
    return id == QLatin1String("file.print") && printTarget() == PrintTarget::None ? tr("nothing to print")
                                                                                   : QString();
  };
  auto* quickAccess = new QuickAccessGroup(*m_registry, std::move(quickHooks));
  // A command's Add to Quick Access (mitcad#1990): its toolbar button's
  // right-click and its row in a group's menu (the command search's rows:
  // where it is made).
  m_ribbon->setQuickAccessEntries(true);

  // Undo and Redo get the system's symbol on macOS, the drawing elsewhere.
  for (const char* id : {"edit.undo", "edit.redo"}) {
    QAction* action = m_registry->action(QString::fromLatin1(id));
    action->setIcon(mac::symbolIcon(
        QLatin1String(id) == QLatin1String("edit.undo") ? QStringLiteral("arrow.uturn.backward")
                                                          : QStringLiteral("arrow.uturn.forward"),
        action->icon()));
  }

  if (floating || topBar) {
#if defined(MITCAD_MAC_UI) && QT_VERSION >= QT_VERSION_CHECK(6, 9, 0)
    // The content goes under the native title bar, which the title bar row
    // replaces (the traffic lights stay). Before the window is shown.
    setWindowFlag(Qt::ExpandedClientAreaHint, true);
    setWindowFlag(Qt::NoTitleBarBackgroundHint, true);
    // Qt would keep the content below the title bar by a content margin.
    setAttribute(Qt::WA_ContentsMarginsRespectsSafeArea, false);
#endif
    auto* titleBar = new TitleBar(m_ribbon, m_registry->action(QStringLiteral("edit.undo")),
                                  m_registry->action(QStringLiteral("edit.redo")),
                                  m_registry->action(QStringLiteral("tools.search")));
    titleBar->setQuickAccess(quickAccess);
    // The ☰ of the hidden menu bar (mitcad#1620), before Undo and Redo,
    // while Preferences › Display › Show the menu bar is cleared; always in
    // the top bar of Windows and Linux, where the menu bar never shows
    // (mitcad#1990).
    titleBar->setMenuButton(new MenuBarButton(menuBar(), uiIconSize(18)));
    const bool rowMenus = floatingTopCards();
    titleBar->setMenuButtonVisible(rowMenus || MenuBarButton::wanted());
    if (!rowMenus) {
      connect(&MenuBarNotifier::instance(), &MenuBarNotifier::shownChanged, titleBar,
              [titleBar](bool) { titleBar->setMenuButtonVisible(MenuBarButton::wanted()); });
    }
    if (rowMenus) {
      // Windows and Linux (mitcad#425): the title row is the window's one
      // top row (mitcad#1990), a flat bar across the view's top: the one
      // left group (mitcad#2129: ☰ and Home, then File, New Design, Open,
      // Save, Design Properties, Print, Undo, Redo and the commands the
      // user added), the document tabs (the document frame puts its tab
      // bar there), the indicators, Preferences, Help and the version.
      // Below it the toolbar panel: the workspace
      // selector, and a card of the workspace's tabs with the search field
      // and under them the tab's groups (createFloatingPanels places
      // both over the view in the Floating layout, createDockedTopBar above
      // the docks in the Docked one, mitcad#2082).
      titleBar->setFloatingRow(true);
      auto* home = new QAction(themeIcon(QStringLiteral("home")), tr("Home"), titleBar);
      // Short, without listing the page's parts (mitcad#5750: "new designs"
      // read as something other than New Design).
      home->setToolTip(tr("Shows the Start page"));
      connect(home, &QAction::triggered, this, [this] {
        qDebug().noquote() << QStringLiteral("Title row: Home");
        // The Start tab is with Design's (Render's tab is alone).
        setRenderWorkspace(false);
        showStartTab();
      });
      TitleBar::RowControls controls;
      controls.home = home;
      controls.file = menuBar()->findChild<QMenu*>(QStringLiteral("fileMenu"), Qt::FindDirectChildrenOnly);
      controls.preferences = m_registry->action(QStringLiteral("tools.preferences"));
      controls.help = menuBar()->findChild<QMenu*>(QStringLiteral("helpMenu"), Qt::FindDirectChildrenOnly);
      titleBar->setRowControls(controls);
      // The Boost development button (mitcad#1990) in the bar's right part,
      // left of the indicators; its × hides it until Preferences › Display
      // shows it again.
      const int boostHeight = uiIconSize(18) + 10;
      auto* boost = new BoostButton(boostHeight, [](const QUrl& url) { openExternalUrl(url); });
      titleBar->setBoostButton(boost);
      boost->applyVisible();
      // The Discord pill (mitcad#2123, mitcad#2159) right of it, as high;
      // its own × hides it (Boost's leaves it) until Preferences › Display
      // shows it again.
      auto* discord = new DiscordButton(m_registry->action(QStringLiteral("help.discord")), boostHeight);
      titleBar->setDiscordButton(discord);
      discord->applyVisible();
      m_titleRow = titleBar;
      // No menu bar under the system's title bar (the owner, 17.11.2026: one
      // bar, not two): the window's menu bar is hidden, its commands' keys
      // the window's (MenuBarReveal::keepShortcuts), and its menus' keys
      // open them from the top bar's File, ? and ☰ (MenuBarReveal's opener).
      MenuBarReveal::instance().watch(menuBar(), [titleBar = QPointer<TitleBar>(titleBar)](QMenu* menu,
                                                                                          const QString& how) {
        if (titleBar != nullptr) {
          titleBar->openMenuByKeys(menu, how);
        }
      });
      if (menuBar()->isHidden()) {
        qDebug().noquote() << (floating ? "Menu bar hidden: Floating" : "Menu bar hidden: Docked");
      }
      // Start is no workspace's: Home shows it, and is its tab's place.
      m_ribbon->setStartButton(titleBar->homeButton());
      m_ribbon->setPanel(titleBar->takeSearchField());
      // Finish Edit in Place right before the search field, while a design
      // is edited in place (mitcad#3617).
      m_ribbon->addBesideSearch(createFinishInPlaceButton());
      // The selector's Drawing opens a drawing, its Render the rendered
      // view, its Design or Make closes the one open.
      connect(m_ribbon, &Ribbon::workspaceRequested, this,
              [this](const QString& workspace) { requestWorkspace(workspace); });
      if (!floating) {
        // The Docked layout (mitcad#2082): the same bar at the window's top,
        // the panel under it across the window, the docks below them.
        createDockedTopBar(titleBar);
      }
      return;
    }
    m_header = new QWidget;
    m_header->setObjectName(QStringLiteral("ribbonHeader"));
    auto* column = new QVBoxLayout(m_header);
    column->setContentsMargins(0, 0, 0, 0);
    column->setSpacing(0);
    column->addWidget(titleBar);
    column->addWidget(m_ribbon);
    return;
  }

  // The Docked layout of macOS, where the system shows the menus: the
  // ribbon's tabs and groups in a tool bar (the top bar of Windows and
  // Linux is createDockedTopBar's).
  QToolBar* bar = addToolBar(tr("Toolbar"));
  bar->setObjectName(QStringLiteral("ribbonToolbar"));
  bar->setMovable(false);
  bar->setFloatable(false);
  // Never offered in the window's menu of its panels (createPopupMenu,
  // whose entries follow the tabs' menu of a right-click on the ribbon's
  // free room, mitcad#5007): its Toolbar entry hid the design's whole
  // ribbon, which nothing brought back but a new design, and the hidden
  // ribbon came back with the design whenever it was in front again
  // (mitcad#1451).
  bar->toggleViewAction()->setVisible(false);
  bar->addWidget(m_ribbon);
  m_ribbon->setPanelMenu([this] { return createPopupMenu(); });
  // The workspace block at the toolbar's left (mitcad#2082), as the
  // toolbar panel has it: Design, Make, Render and Drawing.
  m_ribbon->setWorkspaceSelector();
  connect(m_ribbon, &Ribbon::workspaceRequested, this,
          [this](const QString& workspace) { requestWorkspace(workspace); });
  // The quick-access group at the tabs' row's right end, as high as the
  // tabs: the groups below keep the toolbar's whole width (mitcad#1090: in
  // the bar itself they collapsed at 1280 px). Flat on the row, as the tabs
  // are, Undo and Redo first in it (mitcad#2082).
  const int rowHeight = m_ribbon->tabBar()->sizeHint().height();
  quickAccess->setFocusPolicy(Qt::NoFocus);
  quickAccess->setCompact(rowHeight);
  quickAccess->setFlat(true);
  qDebug().noquote() << QStringLiteral("Quick access group: %1 (Docked)")
                            .arg(quickAccess->isFlat() ? QStringLiteral("flat") : QStringLiteral("a capsule"));
  QList<QWidget*> leading;
  // Named for the tests of the bar's colours (mitcad#1245).
  for (const char* id : {"edit.undo", "edit.redo"}) {
    auto* button = new RibbonButton(m_registry->action(QString::fromLatin1(id)), quickAccess->iconSize());
    button->setObjectName(QLatin1String(id) == QLatin1String("edit.undo") ? QStringLiteral("ribbonToolbarUndo")
                                                                           : QStringLiteral("ribbonToolbarRedo"));
    leading.append(button);
  }
  quickAccess->setLeadingWidgets(leading);
  m_ribbon->addTabRowEndWidget(quickAccess);
  // Unless the user hid it (mitcad#1189): then only Undo and Redo stay.
  quickAccess->applyVisible();
  // The Boost development button (mitcad#1990) after the quick-access
  // group: the system's menu bar has no place for it.
  auto* boost = new BoostButton(rowHeight, [](const QUrl& url) { openExternalUrl(url); });
  m_ribbon->addTabRowEndWidget(boost);
  qDebug().noquote() << QStringLiteral("Boost button row: the tab row (Docked, the system's menu bar)");
  boost->applyVisible();
  // The Discord pill (mitcad#2123, mitcad#2159) right of it, as high as the
  // tabs; the row counts its width before the tabs' (Ribbon::fitTabRow).
  // Its own × hides it until Preferences › Display shows it again.
  auto* discord = new DiscordButton(m_registry->action(QStringLiteral("help.discord")), rowHeight);
  m_ribbon->addTabRowEndWidget(discord);
  discord->applyVisible();
  // The command search field at the tabs' row's right end, as the toolbar
  // panel's card row has it (docs/ui-conventions.md §13, mitcad#2082).
  QWidget* search = TitleBar::createSearchField(m_registry->action(QStringLiteral("tools.search")), rowHeight);
  search->setObjectName(QStringLiteral("ribbonSearch"));
  // Finish Edit in Place right before it, while a design is edited in place
  // (mitcad#3617), as the toolbar panel has it.
  QWidget* finish = createFinishInPlaceButton();
  finish->setMaximumHeight(rowHeight);
  m_ribbon->addTabRowEndWidget(finish);
  m_ribbon->addTabRowEndWidget(search);
}

namespace {

// The Docked top bar's holder in its tool bar (createDockedTopBar): as
// narrow as the window may be, so that the tool bar never moves it into its
// overflow menu (a tool bar does so with a widget whose minimum width does
// not fit); the title row and the panel clip and fold at the right.
class DockedTopHolder : public QWidget {
public:
  using QWidget::QWidget;
  QSize minimumSizeHint() const override { return QSize(160, QWidget::minimumSizeHint().height()); }
};

// Keeps the Docked top bar's tool bar as high as its contents ask and the
// view below it (mitcad#2082). The window's layout can place the docks and
// the view for the tool bar's new height while the tool bar keeps the
// height of the pass before: the toolbar panel changes its height (its
// labels shown or folded for the new width, its pages filled, the Start
// page hiding it) while the window's layout is applying the old one, and
// that pass then counts as done. The tool bar stayed 50 px into the view
// (the panel centred in it), and clicks meant for the view landed on it.
// After any change of the bar, its contents or the window, the bar's
// height is compared with what it asks and the view's top with the bar's
// bottom; where they differ the window is laid out again.
class DockedTopBarKeeper : public QObject {
public:
  DockedTopBarKeeper(QMainWindow* window, QToolBar* bar, QWidget* holder) : QObject(bar), m_window(window), m_bar(bar) {
    window->installEventFilter(this);
    bar->installEventFilter(this);
    holder->installEventFilter(this);
  }

  bool eventFilter(QObject* watched, QEvent* event) override {
    switch (event->type()) {
    case QEvent::LayoutRequest:
    case QEvent::Resize:
    case QEvent::Show:
    case QEvent::Hide:
      checkLater();
      break;
    default:
      break;
    }
    return QObject::eventFilter(watched, event);
  }

private:
  void checkLater() {
    if (m_pending) {
      return;
    }
    m_pending = true;
    TestSync::singleShot(0, this, [this] { check(); });
  }

  void check() {
    m_pending = false;
    const QWidget* central = m_window->centralWidget();
    if (!m_bar->isVisible() || central == nullptr || m_window->layout() == nullptr) {
      return;
    }
    // The height QMainWindow's tool bar area gives the bar: its hint within
    // its minimum and maximum.
    const int wanted = m_bar->sizeHint()
                           .expandedTo(m_bar->minimumSizeHint())
                           .boundedTo(m_bar->maximumSize())
                           .expandedTo(m_bar->minimumSize())
                           .height();
    const int barBottom = m_bar->geometry().bottom() + 1;
    const int viewTop = central->geometry().top();
    if (m_bar->height() == wanted && viewTop >= barBottom) {
      m_tries = 0;
      return;
    }
    // Never a loop of layouts: three passes, then left as it is until the
    // two agree again.
    if (m_tries >= 3) {
      return;
    }
    ++m_tries;
    if (viewTop < barBottom) {
      // The fault itself (a height still on its way through the layouts
      // has the view at the bar's bottom).
      qDebug().noquote() << QStringLiteral("Docked top bar laid out again: tool bar %1 px high, asks %2, view top %3")
                                .arg(m_bar->height())
                                .arg(wanted)
                                .arg(viewTop);
    }
    m_window->layout()->invalidate();
  }

  QMainWindow* m_window;
  QToolBar* m_bar;
  bool m_pending = false;
  int m_tries = 0;
};

} // namespace

void MainWindow::createDockedTopBar(TitleBar* titleBar) {
  QToolBar* bar = addToolBar(tr("Toolbar"));
  bar->setObjectName(QStringLiteral("ribbonToolbar"));
  bar->setMovable(false);
  bar->setFloatable(false);
  // Never offered in the window's menu of its panels (mitcad#1451).
  bar->toggleViewAction()->setVisible(false);
  auto* holder = new DockedTopHolder;
  holder->setObjectName(QStringLiteral("dockedTopBar"));
  holder->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
  auto* column = new QVBoxLayout(holder);
  column->setContentsMargins(0, 0, 0, 0);
  column->setSpacing(0);
  // No minimum of its own from the rows: DockedTopHolder's.
  column->setSizeConstraint(QLayout::SetNoConstraint);
  column->addWidget(titleBar);
  // The toolbar panel under the title row, as far from the window's sides
  // and from the row as the Floating layout has it from the view's
  // (FloatingLayout::kMargin and kGap, less the window's own side gap of
  // the Docked layout, panel::kGap: WindowStyle); the tool bar's gap below
  // it.
  m_dockedPanel = new QWidget(holder);
  m_dockedPanel->setObjectName(QStringLiteral("dockedPanel"));
  auto* panelRow = new QHBoxLayout(m_dockedPanel);
  const int side = FloatingLayout::kMargin - panel::kGap;
  panelRow->setContentsMargins(side, FloatingLayout::kGap, side, 0);
  panelRow->setSpacing(0);
  panelRow->addWidget(m_ribbon);
  // A right-click on an empty part of the toolbar panel: the tabs' menu,
  // then the window's menu of its panels (mitcad#5007).
  m_ribbon->setPanelMenu([this] { return createPopupMenu(); });
  column->addWidget(m_dockedPanel);
  bar->addWidget(holder);
  new DockedTopBarKeeper(this, bar, holder);
  // The parts' places for the UI tests, as they change.
  const auto logLater = [this] { TestSync::singleShot(0, this, [this] { logDockedTopBar(); }); };
  connect(titleBar, &TitleBar::rowPartsChanged, this, logLater);
  connect(m_ribbon, &Ribbon::groupCardsChanged, this, logLater);
  new PlaceWatcher(m_dockedPanel, logLater);
}

void MainWindow::logDockedTopBar() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (m_titleRow == nullptr || m_floating != nullptr || !isVisible()) {
    return;
  }
  QWidget* host = window();
  const auto entry = [host](const QString& part, const QWidget* widget, const QRect& box) {
    const QPoint at = widget->mapTo(host, box.topLeft());
    return QStringLiteral("%1 %2,%3 %4x%5").arg(part).arg(at.x()).arg(at.y()).arg(box.width()).arg(box.height());
  };
  QStringList parts;
  parts << entry(m_titleRow->objectName(), m_titleRow, m_titleRow->rect());
  for (const auto& [part, box] : m_titleRow->rowParts()) {
    parts << entry(part, m_titleRow, box);
  }
  if (m_dockedPanel != nullptr && !m_dockedPanel->isHidden()) {
    parts << entry(QStringLiteral("ribbon"), m_ribbon, m_ribbon->rect());
    for (const auto& [part, box] : m_ribbon->panelParts()) {
      parts << entry(part, m_ribbon, box);
    }
  }
  const QString line = QStringLiteral("Docked top bar: window %1x%2, view top %3; %4")
                           .arg(host->width())
                           .arg(host->height())
                           .arg(m_viewer->mapTo(host, QPoint(0, 0)).y())
                           .arg(parts.join(QStringLiteral("; ")));
  if (line != m_loggedDockedTopBar) {
    m_loggedDockedTopBar = line;
    qDebug().noquote() << line;
  }
}

void MainWindow::createPanels() {
  if (m_nativeUi) {
    m_controller = new BrowserController(*this, this);
    m_controller->browser()->hide();
    m_controller->timeline()->hide();
    m_commandPages = new QStackedWidget(this);
    m_idleInfo = new QLabel;
    m_idleInfo->setWordWrap(true);
    createIdlePage();
    m_palette = new sketch::SketchPalette(*m_sketch, *m_registry, sketchConstraintCommands());
    m_palettePage = m_palette;
    m_commandPages->addWidget(m_palette);
#ifdef MITCAD_MACOS_NATIVE_UI
    // Match the shared palette: Finish stays below the scrolling inputs.
    if (QWidget* finish = m_palette->takeFinish()) {
      auto* footer = new QWidget(m_commandPages);
      footer->setObjectName(QStringLiteral("nativeSketchFooter"));
      footer->setProperty("nativeLayoutContract", true);
      auto* row = new QHBoxLayout(footer);
      const QMargins inset = m_palette->layout()->contentsMargins();
      row->setContentsMargins(inset.left(), 4, inset.right(), inset.bottom());
      row->addStretch(1);
      row->addWidget(finish);
      finish->show();
      footer->show();
      m_nativeSketchFooter = footer;
    }
#endif
    m_commandPages->hide();
    setCentralWidget(m_viewer);
    return;
  }
  if (chromeStyle() == ChromeStyle::Floating) {
    createFloatingPanels();
    return;
  }
  // The browser on the left and the timeline at the bottom.
  m_controller = new BrowserController(*this, this);
  auto* browserDock = new QDockWidget(tr("Browser"), this);
  browserDock->setObjectName(QStringLiteral("browserDock"));
  browserDock->setWidget(m_controller->browser());
  addDockWidget(Qt::LeftDockWidgetArea, browserDock);
  auto* timelineDock = new QDockWidget(tr("Timeline"), this);
  timelineDock->setObjectName(QStringLiteral("timelineDock"));
  timelineDock->setWidget(createTimelinePlace());
  addDockWidget(Qt::BottomDockWidgetArea, timelineDock);
  // Floated, a window the system can tile and resize (mitcad#3259; the
  // Timeline's too, mitcad#3663).
  FloatingPanelWindow::install(browserDock);
  FloatingPanelWindow::install(timelineDock);
  // View › Panels › Browser (mitcad#1975); its Timeline entry is View ›
  // Panels › Timeline, a command with a key (mitcad#3663,
  // browser/MainWindowTimelinePanel.cpp).
  addPanelEntry(browserDock->toggleViewAction(), 1);
  // The Projects panel above the browser (mitcad#145), then the
  // Configuration panel between them (mitcad#1020): split from the
  // browser's dock once Projects is above it (a split moves the second dock
  // after the first, so Projects split from the Configuration dock would
  // have gone below the browser). The Configuration dock shows while the
  // design has options or rows.
  dockProjectsPanel(browserDock);
  // The panel of a link to someone else's publication below it, hidden
  // until a link shows it (mitcad#2459).
  dockCloudLinkPanel();
  QDockWidget* configurationDock = dockConfigurationPanel(browserDock);
  if (configurationDock != browserDock) {
    configurationDock->setVisible(m_controller->configurationBar()->isPresent());
  }
  // The Favorite Parameters dock below them (mitcad#2203), as chosen.
  dockFavoriteParametersPanel(browserDock);

  // At least 300 px times the larger of Text size and Icon size, so that
  // the palette and a command's panel fit at every size, and as wide as the
  // user dragged it (mitcad#1825, GitHub mitcad/Mitcad#336); a page that
  // opens or closes does not change its width, so the view keeps its size.
  m_commandPages = new CommandPages;
  m_idleInfo = new QLabel;
  m_idleInfo->setWordWrap(true);
  m_idleInfo->setAlignment(Qt::AlignTop | Qt::AlignLeft);
  m_idleInfo->setMargin(6);
  createIdlePage();
  m_palette = new sketch::SketchPalette(*m_sketch, *m_registry, sketchConstraintCommands());
  // The palette scrolls when it is longer than the dock, as a command's
  // panel does: the stacked widget reserves every page's minimum height,
  // also the hidden palette's, so each row added to the palette made the
  // window taller (mitcad#412).
  m_palettePage = wrapPalette(m_palette, false);
  m_commandPages->addWidget(m_palettePage);
  auto* commandDock = new QDockWidget(tr("Command"), this);
  commandDock->setObjectName(QStringLiteral("commandDock"));
  commandDock->setWidget(m_commandPages);
  addDockWidget(Qt::RightDockWidgetArea, commandDock);
  // Floated, a window the system can tile and resize (mitcad#3259).
  FloatingPanelWindow::install(commandDock);
  // Its edge dragged wider is remembered and restored at the next start
  // (mitcad#1825), as the Projects panel's; the palette's rows are logged
  // again at a new width, for UI tests.
  auto* commandWidth = new CommandDockWidth(*this, *commandDock);
  commandWidth->resized = [this] {
    if (m_mode == Mode::Sketch && m_palette != nullptr && m_commandPages->currentWidget() == m_palettePage &&
        m_palette->isVisible()) {
      m_palette->logLayout();
    }
  };
  // Not over a kept arrangement of the docks, which has the width the dock
  // had at quit (mitcad#2070).
  TestSync::singleShot(100, commandWidth, [this, commandWidth] {
    if (!m_dockStateRestored) {
      commandWidth->restore();
    }
  });
  // View › Command shows it again once its close button or the window's
  // menu of its panels hid it, as View › Browser and View › Timeline do
  // theirs (mitcad#1455: nothing brought it back). After View › Projects,
  // in the order of that menu.
  addPanelEntry(commandDock->toggleViewAction(), 3);
  // Shown again for a command's panel while closed (mitcad#2857).
  watchCommandDock(*commandDock);
  // The Render workspace's docks (mitcad#2013), hidden until its tab shows.
  addRenderPanels();
  // The Drawing workspace's Drawings dock (mitcad#2620), hidden until a
  // drawing opens.
  addDrawingsCard();
  // The timeline as the strip or the History list (mitcad#2427).
  followTimelinePresentation();
}

void MainWindow::createFloatingPanels() {
  // Cards over the view instead of docks; the same panels inside.
  m_controller = new BrowserController(*this, this);

  auto* browserCard = new GlassCard;
  browserCard->setObjectName(QStringLiteral("browserDock"));
  browserCard->setTitle(tr("Browser"));
  browserCard->setCollapsible(true);
  // The magnifier first (mitcad#350): Find in Design.
  QToolButton* find = m_controller->findButton();
  find->setIconSize(uiIconSize(14, 14));
  browserCard->addHeaderWidget(find);
  find->show();
  // The failed features' badge, in the header: a red capsule (its own
  // style, BrowserController), small.
  QToolButton* failures = m_controller->failures();
  failures->setIconSize(uiIconSize(12, 12));
  browserCard->addHeaderWidget(failures);
  // The warnings' badge beside it, yellow (mitcad#170): its triangle and
  // count only, so that both fit the header (mitcad#961).
  m_controller->setCompactBadges(true);
  QToolButton* warnings = m_controller->warnings();
  warnings->setIconSize(uiIconSize(12, 12));
  browserCard->addHeaderWidget(warnings);
  browserCard->setContent(m_controller->browser(), QMargins(6, 0, 6, 8));

  auto* timelineCard = new GlassCard;
  timelineCard->setObjectName(QStringLiteral("timelineDock"));
  timelineCard->setCapsule(true);
  timelineCard->setContent(createTimelinePlace(), GlassCard::barMargins());
  m_timelineCard = timelineCard; // a card of the left column as the History list (mitcad#2427)
  // Collapsed as the user left them (mitcad#6572); the timeline's card as
  // it becomes the History list (applyTimelinePresentation).
  restoreCardCollapsed(browserCard, kBrowserCardCollapsedKey, QStringLiteral("Browser"));
  keepCardCollapsed(browserCard, kBrowserCardCollapsedKey, QStringLiteral("Browser"));
  keepCardCollapsed(timelineCard, kTimelineListCardCollapsedKey, QStringLiteral("Timeline"));

  m_commandPages = new QStackedWidget;
  m_idleInfo = new QLabel;
  m_idleInfo->setWordWrap(true);
  m_idleInfo->setAlignment(Qt::AlignTop | Qt::AlignLeft);
  m_idleInfo->setMargin(6);
  createIdlePage();
  m_palette = new sketch::SketchPalette(*m_sketch, *m_registry, sketchConstraintCommands());
  // The card is as high as its page asks for within the view's height
  // (commandContentHeight); the palette scrolls in it when the card is
  // shorter than its rows (mitcad#470: without, the stacked widget squeezed
  // the rows below their size hint and they overlapped).
  m_palettePage = wrapPalette(m_palette, true);
  m_commandPages->addWidget(m_palettePage);
  m_commandCard = new GlassCard;
  m_commandCard->setObjectName(QStringLiteral("commandDock"));
  // A stacked widget normally reserves the minimum size of every page,
  // including the hidden sketch palette. Size this card for its active page.
  m_commandPages->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Ignored);
  m_commandCard->setContent(m_commandPages, QMargins(8, 8, 8, 8));
  m_commandCard->hide(); // nothing to say while idle (updateCommandCard)

  setUpViewPanes(); // the view in its area (mitcad#7663)
  m_floating = new FloatingLayout(m_viewPanes, m_header, this);
  if (m_titleRow != nullptr) {
    // Windows and Linux (mitcad#425): the title row, a bar flush with the
    // view's top and edges, below it the toolbar panel (mitcad#1990); the
    // cards below them. Both take the mouse on their whole width.
    m_floating->setFlushRow(m_titleRow);
    m_floating->addTopRow(m_titleRow, [row = m_titleRow] { return row->rowParts(); });
    connect(m_titleRow, &TitleBar::rowPartsChanged, m_floating, &FloatingLayout::requestLayout);
    m_floating->addTopRow(m_ribbon, [ribbon = m_ribbon] { return ribbon->panelParts(); }, m_ribbon->panelRowParts());
    connect(m_ribbon, &Ribbon::groupCardsChanged, m_floating, &FloatingLayout::requestLayout);
    // The orientation cube in the panel's upper right corner beside the
    // tabs, the search moved left, when it fits there (mitcad#2872, GitHub
    // mitcad/Mitcad#916): only with Preferences › Display › Compact view
    // (mitcad#3093), which every window follows at once.
    m_floating->setRowCubeCorner(
        m_ribbon, [ribbon = m_ribbon] { return ribbon->panelFreeCorner(); },
        [ribbon = m_ribbon](const QRect& cutout) { ribbon->setPanelCutout(cutout); });
    m_floating->setCompactCorner(savedCompactView());
    connect(&CompactViewNotifier::instance(), &CompactViewNotifier::compactViewChanged, m_floating,
            &FloatingLayout::setCompactCorner);
  }
  // The Projects card above the browser's (mitcad#145), the Configuration
  // card between them (mitcad#1020).
  addProjectsCard();
  // The panel of a link to someone else's publication beside it, hidden
  // until a link shows it (mitcad#2459).
  addCloudLinkCard();
  addConfigurationCard();
  // The Favorite Parameters card below them (mitcad#2203), as chosen.
  addFavoriteParametersCard();
  // As high as its rows, down to the card below it (the timeline) before
  // it scrolls (mitcad#425), sharing the left column with the cards above
  // it (mitcad#1020). On every platform: macOS's cap of 55 % of the view,
  // kept by the owner on 18.10.2026, was lifted by the owner for
  // mitcad#1020 on 31.10.2026.
  // Its width: with the Rows background as wide as its rows up to a share
  // of the view, with Card as the user dragged it and remembered
  // (mitcad#1932).
  const int rememberedBrowserWidth = savedBrowserCardWidth();
  if (rememberedBrowserWidth > 0) {
    qInfo().noquote() << QStringLiteral("Browser card width %1 (remembered)").arg(rememberedBrowserWidth);
  }
  FloatingLayout::Sizing browserSizing{rememberedBrowserWidth > 0 ? rememberedBrowserWidth : kBrowserCardWidth,
                                       [browser = m_controller->browser()] { return browser->contentHeight(); }, 1.0};
  browserSizing.widthFor = [browserCard, browser = m_controller->browser()](int viewWidth, int contentHeight) {
    return browserCardWidthFor(browserCard, browser, viewWidth, contentHeight);
  };
  m_floating->addCard(browserCard, FloatingLayout::Anchor::TopLeft, browserSizing);
  connect(browserCard, &GlassCard::widthChosen, this, [browserCard] {
    // As the layout placed it (within the view).
    saveBrowserCardWidth(browserCard->slot().width());
    qInfo().noquote() << QStringLiteral("Browser card width %1 remembered").arg(savedBrowserCardWidth());
  });
  // Where its width grip is, for UI tests: "Browser card edge at x,y" (main
  // window coordinates) when it moved, "Browser card edge: none" with Rows.
  // Also when the background changes (the grip comes or goes in place).
  const auto logBrowserEdge = std::make_shared<std::function<void()>>([browserCard, logged = QString()]() mutable {
    if (!uiPlacesLogged() || !browserCard->isVisible()) {
      return;
    }
    QString line = QStringLiteral("Browser card edge: none");
    if (browserCard->isWidthAdjustable()) {
      const QPoint at = GlassCard::mapToHost(browserCard, browserCard->widthGripCenter());
      line = QStringLiteral("Browser card edge at %1,%2").arg(at.x()).arg(at.y());
    }
    if (line != logged) {
      logged = line;
      qDebug().noquote() << line;
    }
  });
  new PlaceWatcher(browserCard, [logBrowserEdge] { (*logBrowserEdge)(); });
  // The user's split of the left column, as last dragged (mitcad#1020).
  m_floating->setSplitKey(QStringLiteral("floating/leftSplit"));
  m_floating->addCard(timelineCard, FloatingLayout::Anchor::Bottom);
  // As wide as the Docked panel at least is: 300 px times the larger of Text
  // size and Icon size, so that the Sketch Palette and a command's panel fit
  // it at every size (mitcad#1846, as mitcad#1825 for Docked). Dragged
  // wider by its left edge, the edge toward the view, never narrower than
  // that, and remembered as the Docked panel's width is (mitcad#5423, a
  // wide answer such as Interference's pairs read more easily): the right
  // edge stays.
  const int commandMinimum = commandPanelMinimumWidth();
  const QString commandWidthKey = QStringLiteral("floating/commandCardWidth");
  const int rememberedCommandWidth = QSettings().value(commandWidthKey).toInt();
  if (rememberedCommandWidth > 0) {
    qInfo().noquote() << QStringLiteral("Command card width %1 (remembered, at least %2)")
                             .arg(rememberedCommandWidth)
                             .arg(commandMinimum);
  }
  m_commandCard->setWidthAdjustable(commandMinimum, Qt::LeftEdge);
  connect(m_commandCard, &GlassCard::widthChosen, this, [card = m_commandCard, commandMinimum, commandWidthKey] {
    // As the layout placed it (within the view).
    const int width = std::max(card->slot().width(), commandMinimum);
    QSettings().setValue(commandWidthKey, width);
    qInfo().noquote() << QStringLiteral("Command card width %1 remembered").arg(width);
  });
  // Where its width grip is, for UI tests: "Command card edge at x,y" (main
  // window coordinates) when it moved.
  new PlaceWatcher(m_commandCard, [card = m_commandCard, logged = QString()]() mutable {
    if (!uiPlacesLogged() || !card->isVisible() || !card->isWidthAdjustable()) {
      return;
    }
    const QPoint at = GlassCard::mapToHost(card, card->widthGripCenter());
    const QString line = QStringLiteral("Command card edge at %1,%2").arg(at.x()).arg(at.y());
    if (line != logged) {
      logged = line;
      qDebug().noquote() << line;
    }
  });
  m_floating->addCard(m_commandCard, FloatingLayout::Anchor::TopRight,
                      {std::max(rememberedCommandWidth, commandMinimum), [this] { return commandContentHeight(); },
                       1.0, false});
  // The message band above the timeline (mitcad#1042); its stub opens the
  // history above it.
  m_messageBand = new MessageBand(*m_messages);
  m_floating->setMessageBand(m_messageBand);
  connect(m_messageBand, &MessageBand::historyRequested, this,
          [this] { toggleMessageHistory(m_messageBand->stubRect(), m_messageBand); });
  // The pointer over its message paints the places of the feature it is
  // about (mitcad#1327), or those it names itself (mitcad#3273).
  connect(m_messageBand, &MessageBand::noticeHovered, this, [this](const QString& feature, const QJsonArray& places) {
    hoverMessagePlaces(QStringLiteral("message band"), feature, places);
  });
  connect(m_controller->browser(), &BrowserPanel::contentHeightChanged, m_floating,
          &FloatingLayout::requestLayout);
  // A folded or unfolded Sketch Palette section (mitcad#5526): the Command
  // card is as high as the palette at once (commandContentHeight).
  connect(m_palette, &sketch::SketchPalette::sectionFolded, m_floating, &FloatingLayout::requestLayout);
  // Its card, or a box behind each row (Preferences, mitcad#419).
  // Its width follows its rows and the share of the view they may take
  // (mitcad#1932).
  followBrowserBackground(browserCard, m_controller->browser(),
                          [floating = QPointer<FloatingLayout>(m_floating), logBrowserEdge] {
                            if (floating != nullptr) {
                              floating->requestLayout();
                            }
                            (*logBrowserEdge)();
                          });
  // A design that opens is folded when its rows would not fit the card at
  // its largest (mitcad#426).
  m_controller->browser()->setAvailableHeight(
      [this, browser = m_controller->browser()] { return m_floating->maximumContentHeight(browser); });
  connect(m_commandPages, &QStackedWidget::currentChanged, this, [this] { updateCommandCard(); });
  setCentralWidget(m_floating);
  m_floating->watchContent(m_idlePage);
  if (auto* scroll = qobject_cast<QScrollArea*>(m_idlePage)) {
    m_floating->watchContent(scroll->widget());
  }
  m_floating->watchContent(m_palette);

  // View › Panels shows and hides the Browser's card as it did the dock;
  // the Timeline's is View › Panels › Timeline, a command with a key
  // (mitcad#3663, browser/MainWindowTimelinePanel.cpp).
  {
    auto* action = new QAction(tr("Browser"), this);
    action->setCheckable(true);
    action->setChecked(true);
    connect(action, &QAction::toggled, browserCard, &QWidget::setVisible);
    addPanelEntry(action, 1);
  }
  // The Render workspace's cards (mitcad#2013), hidden until its tab shows.
  addRenderPanels();
  // The Drawing workspace's Drawings card (mitcad#1990), hidden until a
  // drawing opens.
  addDrawingsCard();
  // The timeline as the strip or the History list (mitcad#2427).
  followTimelinePresentation();
}

QWidget* MainWindow::createTimelinePlace() {
  // The timeline, and while a sketch is edited the sketch's points, curves,
  // constraints and dimensions in creation order in its place (mitcad#1492):
  // a sketch's items are solved together, so the timeline's marker and its
  // rollback mean nothing for them.
  m_timelinePlace = new QStackedWidget;
  m_timelinePlace->setObjectName(QStringLiteral("timelinePlace"));
  m_timelinePlace->addWidget(m_controller->timeline());
  m_sketchItems = new sketch::SketchItemList(*m_sketch);
  m_timelinePlace->addWidget(m_sketchItems);
  m_timelinePlace->setCurrentWidget(m_controller->timeline());
  // After the list's own connection, so that it shows the sketch's items
  // as it comes into the timeline's place.
  connect(m_sketch, &sketch::SketchController::changed, this, &MainWindow::updateTimelinePlace);
  // Or above the timeline (mitcad#5214, Preferences › Display › Sketch
  // steps; browser/MainWindowSketchSteps.cpp).
  installSketchSteps();
  return m_timelinePlace;
}

void MainWindow::sizeTimelinePlace(bool sketching) {
  // Floating: only the page in sight sizes the place (mitcad#1760). A stack
  // takes its pages' largest size, so the timeline's band for its marker
  // made the sketch's list as tall as the timeline, and a taller list would
  // have made the timeline's card taller outside sketch mode. A page that
  // ignores its height counts nothing for it. The card floats over the
  // view, so the view keeps its size either way.
  // Docked: the panel keeps the timeline's height and the list keeps its
  // row in the middle of it (SketchItemList::resizeEvent). A shorter panel
  // made the view taller while a sketch was edited, and the view keeps its
  // scale per view height, so every sketch left the design drawn at
  // another size (ui-sketch3d's later picks missed).
  if (m_floating == nullptr) {
    return;
  }
  // As the History list (mitcad#2427) the page in sight fills the card of
  // the left column.
  const bool listed = m_controller->timeline()->presentation() == TimelineWidget::Presentation::List;
  const auto follow = [listed](QWidget* page, bool sizes) {
    QSizePolicy policy = page->sizePolicy();
    policy.setVerticalPolicy(sizes ? (listed ? QSizePolicy::Expanding : QSizePolicy::Fixed) : QSizePolicy::Ignored);
    page->setSizePolicy(policy);
  };
  follow(m_controller->timeline(), !sketching);
  follow(m_sketchItems, sketching);
  m_timelinePlace->updateGeometry();
  // At once, so that the page in sight is laid out (and its places logged)
  // in the card's new height only.
  m_floating->layoutNow();
}

void MainWindow::updateTimelinePlace() {
  if (m_timelinePlace == nullptr) {
    return;
  }
  // With Sketch steps Above the timeline (mitcad#5214) the timeline stays
  // in its place while a sketch is edited, its steps above it.
  const bool sketching = m_sketch->isActive();
  const bool above = sketching && !sketchStepsReplaceTimeline();
  const bool replaced = sketching && !above;
  if (!above) {
    takeSketchStepsBack();
  }
  QWidget* shown = replaced ? static_cast<QWidget*>(m_sketchItems) : m_controller->timeline();
  if (m_timelinePlace->currentWidget() != shown) {
    // The place takes the page's height while the page that fits it shows:
    // the list after it has come in, the timeline before it comes back, so
    // that neither is laid out (and its places logged) in the other's
    // height.
    if (replaced) {
      m_timelinePlace->setCurrentWidget(shown);
      sizeTimelinePlace(true);
    } else {
      sizeTimelinePlace(false);
      m_timelinePlace->setCurrentWidget(shown);
    }
    qDebug().noquote() << (replaced ? QStringLiteral("Sketch item list in the timeline's place")
                                    : QStringLiteral("Timeline back in its place"));
    if (replaced) {
      m_sketchItems->logPlaces();
    }
  }
  followSketchStepsAbove(above);
}

void MainWindow::createIdlePage() {
  m_idleInfo->setObjectName(QStringLiteral("selectionInfo"));
  m_idleInfo->setTextInteractionFlags(Qt::TextSelectableByMouse);
  m_idlePage = new QWidget;
  auto* layout = new QVBoxLayout(m_idlePage);
  layout->setContentsMargins(0, 0, 0, 0);
  // The card's busy mark (mitcad#4944, docs/ui-conventions.md "Busy without
  // moving") at its top right corner, over the text, while a measurement
  // is read off the UI thread: it takes no room of the card's, so nothing
  // moves. Measuring… shows in the waiting line once the mark shows.
  auto* infoPlace = new QGridLayout;
  infoPlace->setContentsMargins(0, 0, 0, 0);
  infoPlace->addWidget(m_idleInfo, 0, 0);
  m_idleBusy = new BusyMark;
  m_idleBusy->setObjectName(QStringLiteral("selectionInfoBusy"));
  // Over the text, it keeps no room of its own while hidden: a card with
  // nothing selected stays as low as before (the view's corner below it).
  QSizePolicy busyPolicy = m_idleBusy->sizePolicy();
  busyPolicy.setRetainSizeWhenHidden(false);
  m_idleBusy->setSizePolicy(busyPolicy);
  infoPlace->addWidget(m_idleBusy, 0, 0, Qt::AlignTop | Qt::AlignRight);
  // Select Parent's and Select Child's arrows right of the text (mitcad#5212).
  createSelectionStepButtons(infoPlace);
  // Its settings button after them, at the heading row's right end
  // (mitcad#6009).
  createSelectionCardSettingsButton(infoPlace);
  connect(m_idleBusy, &BusyMark::shownChanged, this, [this](bool on, qint64 ms) {
    qDebug().noquote() << QStringLiteral("Selection card busy mark %1 after %2 ms")
                              .arg(on ? QStringLiteral("shown") : QStringLiteral("hidden"))
                              .arg(ms);
    // Not while a job holds the model (mitcad#6114): the card is made again
    // when its reads have ended.
    if (m_idleInfo != nullptr && m_cardReads.pending() && !modelHeld()) {
      updateIdleCard(); // the waiting lines say Measuring…
    }
  }, Qt::QueuedConnection);
  layout->addLayout(infoPlace);
  // The selected body's material and print settings on the Make tab
  // (mitcad#1049): under the selection's text.
  m_makeCard = createMakeCard();
  layout->addWidget(m_makeCard);
  // The CREATE commands that fit the selection (mitcad#619): under the
  // selection's text, above Autoselect.
  m_selectionCreate = new SelectionCreatePanel;
  layout->addWidget(m_selectionCreate);
  connect(m_selectionCreate, &SelectionCreatePanel::commandRequested, this, [this](const QString& id) {
    if (m_mode != Mode::Idle) {
      return;
    }
    const CommandDef* def = m_registry->find(id);
    qDebug().noquote() << QStringLiteral("Selection card create chose %1").arg(def != nullptr ? def->name : id);
    // As the ribbon starts it: the selection goes to its inputs.
    trigger(id);
  });
  // The selected components' commands (mitcad#4355): a second row under
  // the Create row.
  m_selectionComponent = new SelectionCreatePanel(tr("Component", "selection card: the selected components' row"),
                                                  QStringLiteral("selectionComponent"), kSelectionComponentButtons);
  layout->addWidget(m_selectionComponent);
  connect(m_selectionComponent, &SelectionCreatePanel::commandRequested, this,
          [this](const QString& id) { selectionComponentChosen(id); });
  watchSelectionCardButtons();
  m_autoselect = new AutoselectPanel;
  layout->addWidget(m_autoselect);
  layout->addStretch();
  connect(m_autoselect, &AutoselectPanel::toggleRequested, this, [this](const Selection& candidates) {
    if (m_mode == Mode::Idle && !modelBusy()) {
      setSelection(toggleSelectionGroup(m_selection, candidates));
    }
  });
  connect(m_autoselect, &AutoselectPanel::clearRequested, this, [this] {
    if (m_mode == Mode::Idle && !modelBusy()) {
      clearSelection();
    }
  });
  connect(m_autoselect, &AutoselectPanel::previewChanged, this, [this](const Selection& candidates) {
    const Selection preview = m_mode == Mode::Idle && !modelBusy() ? candidates : Selection();
    if (preview != m_autoselectPreview) {
      m_autoselectPreview = preview;
      qDebug().noquote() << "Autoselect preview:" << summarize(preview);
    }
    if (!modelBusy()) {
      updateIdleView();
    }
  });
  // The page scrolls when the selection's lines are longer than its place,
  // in the floating command card and in the docked command panel: in a
  // dock, the page's minimum height was the dock's, and a selection of
  // many bodies (8 measured lines) made the window taller than the screen
  // (mitcad#560), as the palette's rows did (mitcad#412). Transparent: the
  // card's glass or the dock's surface shows through, as before.
  if (!m_nativeUi) {
    // As wide as the scroll area shows, never wider (mitcad#1178): a
    // section wider than its place (a drop-down of long names) had its
    // right edge, the group box's frame with it, cut by the card. The
    // sections are squeezed to the card's width instead, every frame whole
    // with the card's margin on both sides.
    m_idlePage->setSizePolicy(QSizePolicy::Ignored, m_idlePage->sizePolicy().verticalPolicy());
    auto* scroll = new QScrollArea;
    scroll->setWidgetResizable(true);
    scroll->setFrameShape(QFrame::NoFrame);
    scroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    // Tab still reaches a long card, to scroll it; a click on one of the
    // card's buttons leaves the keyboard where it was (mitcad#6453): Qt
    // gives a click's focus to the first widget above the one clicked that
    // takes it, which was this scroll area.
    scroll->setFocusPolicy(Qt::TabFocus);
    scroll->setWidget(m_idlePage);
    scroll->setAutoFillBackground(false);
    scroll->viewport()->setAutoFillBackground(false);
    m_idlePage->setAutoFillBackground(false);
    m_idlePage = scroll;
  }
  m_commandPages->addWidget(m_idlePage);
}

int MainWindow::commandContentHeight() const {
  QWidget* page = m_commandPages->currentWidget();
  auto* scroll = qobject_cast<QScrollArea*>(page);
  int below = 0;
  if (scroll == nullptr && page != nullptr && page != m_idlePage) {
    // A command's page (mitcad#655): its inputs scroll, OK and Cancel stay
    // under them; they add their height.
    scroll = page->findChild<QScrollArea*>(QString(), Qt::FindDirectChildrenOnly);
    if (scroll != nullptr) {
      below = std::max(0, page->sizeHint().height() - scroll->sizeHint().height());
      // Buttons that take two lines in the card's width (mitcad#7113).
      const auto* buttons = page->findChild<QWidget*>(QStringLiteral("commandButtons"), Qt::FindDirectChildrenOnly);
      if (buttons != nullptr && buttons->hasHeightForWidth() && page->layout() != nullptr) {
        const QMargins margins = page->layout()->contentsMargins();
        const int width = m_commandCard->width() - 16 - margins.left() - margins.right();
        below += std::max(0, buttons->heightForWidth(width) - buttons->sizeHint().height());
      }
    }
  }
  if (scroll != nullptr) {
    QWidget* content = scroll->widget();
    if (content == nullptr) {
      return below;
    }
    // The width the inputs get: the card's less its margins, the page's
    // side margins (mitcad#655: else a wrapped row is counted too low and
    // the last row hides under OK and Cancel) and a scroll bar's.
    int inset = 0;
    if (page != nullptr && page != scroll && page->layout() != nullptr) {
      const QMargins margins = page->layout()->contentsMargins();
      inset = margins.left() + margins.right();
    }
    const int width = m_commandCard->width() - 16 - inset - scroll->verticalScrollBar()->sizeHint().width();
    const int wrapped = content->hasHeightForWidth() ? content->heightForWidth(width) : -1;
    const int height = wrapped >= 0 ? wrapped : content->sizeHint().height();
    if (auto* panel = qobject_cast<CommandPanel*>(content)) {
      return std::max(panel->steadyHeight(height, width) + 2 + below, panel->tabsHeight());
    }
    return height + 2 + below;
  }
  if (page == m_idlePage) {
    const int height = m_idlePage->layout()->totalHeightForWidth(m_commandCard->width() - 16);
    return height >= 0 ? height : m_idlePage->sizeHint().height();
  }
  return page != nullptr ? page->sizeHint().height() : 0;
}

void MainWindow::updateCommandCard() {
  if (m_commandCard == nullptr) {
    return;
  }
  const bool idle = m_commandPages->currentWidget() == m_idlePage;
  m_commandCard->setVisible(!(idle && m_idleInfo->text().isEmpty() && !m_autoselect->available() &&
                              m_selectionCreate->entries().isEmpty() &&
                              (m_selectionComponent == nullptr || m_selectionComponent->entries().isEmpty()) &&
                              (m_sketchKindRow == nullptr || m_sketchKindRow->isHidden())));
  m_floating->requestLayout();
}

void MainWindow::toggleMessageHistory(const QRect& anchor, QWidget* opener) {
  if (m_messageHistory->isVisible()) {
    m_messageHistory->dismiss();
    return;
  }
  m_messageHistory->open(anchor, opener);
}

QRect MainWindow::messageHistoryAnchor(QWidget** opener) const {
  // Where the history's own controls are (mitcad#2864): the Docked
  // button; the band, in full or its stub; else above the Floating
  // timeline, where the band would be; else the window's bottom middle.
  *opener = nullptr;
  const auto rectOf = [](QWidget* widget) {
    return QRect(GlassCard::mapToHost(widget, QPoint(0, 0)), widget->size());
  };
  if (m_messageHistoryButton != nullptr && m_messageHistoryButton->isVisible()) {
    *opener = m_messageHistoryButton;
    return rectOf(m_messageHistoryButton);
  }
  if (m_messageBand != nullptr && m_messageBand->isVisible() && m_messageBand->hasMessage()) {
    *opener = m_messageBand;
    return m_messageBand->stubRect();
  }
  if (m_timelineCard != nullptr && m_timelineCard->isVisible()) {
    return rectOf(m_timelineCard.data());
  }
  return QRect(width() / 2, height() - 8, 1, 1);
}

void MainWindow::openMessageHistory() {
  // Opened, not toggled: the menu entry always shows it (refilled when it
  // is open already).
  QWidget* opener = nullptr;
  const QRect anchor = messageHistoryAnchor(&opener);
  qDebug().noquote() << QStringLiteral("Message history opened from the menu");
  m_messageHistory->open(anchor, opener);
}

QString MainWindow::graphicsReadout() const {
  return m_rendererLabel != nullptr ? m_rendererLabel->text() : QString();
}

bool MainWindow::isAvailable(const CommandDef& def) const {
  // A design lent to Edit in Place elsewhere (mitcad#3411): none of its
  // commands, by key either, while its tabs take clicks; Finish in the
  // window that edits it gives them back.
  if (m_inPlaceBorrower) {
    return false;
  }
  // A read-only window (mitcad#89), and the Mode Play (mitcad#5279): only
  // what changes no design.
  if (keepsNoChange() && !changesNothing(def)) {
    return false;
  }
  // The Mode Joints poses nothing (mitcad#5279): trigger() says why.
  if (def.id == QLatin1String("assemble.pose") && !posingRefusal().isEmpty()) {
    return false;
  }
  if (m_mode == Mode::Command) {
    // While a command whose picks apply at once runs in a sketch
    // (mitcad#3836: Project), the sketch's commands are available as in
    // the sketch: another one ends it first (trigger), as it ends a sketch
    // tool; Construction (X) sets the mode its next picks take.
    if (pickApplyingInSketch() && def.mode == CommandDef::Mode::Sketch) {
      // On the sheet, those a drawing sketch takes (mitcad#6318).
      if (m_commandOnSheet && !sheetSketchCommand(def.id)) {
        return false;
      }
      return !def.enabled || def.enabled();
    }
    // Measure also opens over a modeling command (mitcad#2769).
    return (def.duringCommands || opensOverCommand(def)) && (!def.enabled || def.enabled());
  }
  // A 3D sketch takes no 2D sketch tools and has no profiles (mitcad#1524).
  if (m_mode == Mode::Sketch && !sketch3dRefusal(def).isEmpty()) {
    return false;
  }
  switch (def.mode) {
  case CommandDef::Mode::Model:
    // A panel that runs over the open sketch (Add Annotation…, mitcad#5780).
    if (def.kind == CommandDef::Kind::Feature && runsInOpenSketch(def)) {
      break;
    }
    if (m_mode == Mode::Sketch && def.kind == CommandDef::Kind::Feature) {
      // Extrude and Revolve from a sketch finish it first; so does
      // Intersection Curve from a 2D sketch (mitcad#4713).
      const InputDef* input = def.primarySelection();
      if ((input == nullptr || !input->filter.testFlag(SelectKind::Profile)) && !finishesOpenSketch(def)) {
        return false;
      }
      break;
    }
    // Edit Parameters over a 2D sketch, which stays open (mitcad#2951).
    if (runsInOpenSketch(def)) {
      break;
    }
    if (m_mode != Mode::Idle) {
      return false;
    }
    break;
  case CommandDef::Mode::Sketch:
    // A drawing sketch in the Design sketch editor on the sheet
    // (mitcad#5845): the commands it takes.
    if (m_mode != Mode::Sketch && !(sheetSketchOpen() && sheetSketchCommand(def.id))) {
      return false;
    }
    break;
  case CommandDef::Mode::Any:
    break;
  }
  return !def.enabled || def.enabled();
}

bool MainWindow::pickApplyingInSketch() const {
  return m_mode == Mode::Command && m_commandInSketch && m_session != nullptr && m_session->def().appliesEachPick &&
         !m_overSession;
}

bool MainWindow::endsPickApplyingCommand(const CommandDef& def) const {
  // Construction (X) sets the mode the next picks' curves take
  // (mitcad#2786), and what runs over a command leaves it.
  return pickApplyingInSketch() && def.mode == CommandDef::Mode::Sketch && !def.duringCommands &&
         (!m_commandOnSheet || sheetSketchCommand(def.id)) &&
         def.id != QStringLiteral("sketch.construction");
}

QString MainWindow::unavailableReason(const CommandDef& def) const {
  // As isAvailable decides, in its order.
  if (windowReadOnly() && !changesNothing(def)) {
    return tr("the design is open read-only");
  }
  // The Mode (mitcad#5279).
  if (keepsNoChange() && !changesNothing(def)) {
    return tr("the Mode is Play, which keeps no change");
  }
  if (def.id == QLatin1String("assemble.pose") && !posingRefusal().isEmpty()) {
    return tr("the Mode is Joints, which poses nothing");
  }
  if (m_mode == Mode::Command && !def.duringCommands && !opensOverCommand(def) &&
      !(pickApplyingInSketch() && def.mode == CommandDef::Mode::Sketch)) {
    const QString over = overCommandRefusal(def);
    return over.isEmpty() ? tr("finish or cancel the open command first") : over;
  }
  if (m_mode == Mode::Sketch) {
    if (const QString refused = sketch3dRefusal(def); !refused.isEmpty()) {
      return refused;
    }
  }
  if (m_mode != Mode::Command && !runsInOpenSketch(def)) {
    if (def.mode == CommandDef::Mode::Model && m_mode == Mode::Sketch && !finishesOpenSketch(def)) {
      return tr("finish the sketch first");
    }
    if (def.mode == CommandDef::Mode::Model && m_mode != Mode::Idle) {
      return tr("finish what is open first");
    }
    if (def.mode == CommandDef::Mode::Sketch && m_mode != Mode::Sketch && sheetSketchOpen() &&
        !sheetSketchCommand(def.id)) {
      // A drawing sketch keeps lines, circles and arcs (mitcad#5845).
      return tr("not in a drawing's sketch");
    }
    if (def.mode == CommandDef::Mode::Sketch && m_mode != Mode::Sketch && !sheetSketchOpen()) {
      return tr("only in a sketch");
    }
  }
  if (def.enabled && !def.enabled()) {
    const QString reason = def.disabledReason ? def.disabledReason() : QString();
    return reason.isEmpty() ? tr("not available now") : reason;
  }
  return QString();
}

bool MainWindow::runsInOpenSketch(const CommandDef& def) const {
  // Only what asks for it (a feature such as Extrude finishes the sketch
  // first; Add Annotation…'s panel runs over it, mitcad#5780); in a 3D
  // sketch, which takes only its own commands (mitcad#1524), only what
  // asks for that too.
  if (!def.inSketch || def.mode != CommandDef::Mode::Model || m_mode != Mode::Sketch) {
    return false;
  }
  return def.inSketch3d || m_sketch3d == nullptr || !m_sketch3d->isActive();
}

bool MainWindow::finishesOpenSketch(const CommandDef& def) const {
  // Only the feature that asks for it (mitcad#4713), only from a 2D sketch.
  return def.finishesSketch && def.mode == CommandDef::Mode::Model && def.kind == CommandDef::Kind::Feature &&
         m_mode == Mode::Sketch && (m_sketch3d == nullptr || !m_sketch3d->isActive());
}

QString MainWindow::modeHint(const CommandDef& def) const {
  // Only when the mode is all that keeps it from running, as isAvailable
  // decides: not in a read-only window or in Play (mitcad#5279), a panel
  // or a 3D sketch's refusal.
  if (keepsNoChange() && !changesNothing(def)) {
    return QString();
  }
  if (def.mode == CommandDef::Mode::Sketch && m_mode == Mode::Idle && !sheetSketchOpen()) {
    return tr("Open a sketch first: %1").arg(m_registry->shortcutHint(QStringLiteral("sketch.create")));
  }
  if (def.mode == CommandDef::Mode::Model && m_mode == Mode::Sketch && sketch3dRefusal(def).isEmpty() &&
      !runsInOpenSketch(def)) {
    if (def.kind == CommandDef::Kind::Feature) {
      // Extrude and Revolve take a sketch's profiles in the sketch;
      // Intersection Curve finishes a 2D sketch itself (mitcad#4713).
      const InputDef* input = def.primarySelection();
      if ((input != nullptr && input->filter.testFlag(SelectKind::Profile)) || finishesOpenSketch(def)) {
        return QString();
      }
    }
    // Not when it would still wait after the sketch (a drawing's tools,
    // Center of Mass without bodies).
    if (def.enabled && !def.enabled()) {
      return QString();
    }
    return tr("Finish the sketch first: %1").arg(m_registry->shortcutHint(QStringLiteral("sketch.finish")));
  }
  return QString();
}

void MainWindow::updateActions() {
  // A queued signal can reach this while a load or another model job is
  // processing events. Command availability reads the document.
  if (!modelReadableNow()) {
    if (!m_actionRefreshPending) {
      m_actionRefreshPending = true;
      whenIdle(this, [this] {
        // A refresh at the end of the job can already have done this work.
        if (m_actionRefreshPending) {
          updateActions();
        }
      });
    }
    return;
  }
  m_actionRefreshPending = false;
  // Preferences › Sketch › Show Autoselect after sketching (mitcad#3797).
  m_autoselect->setActive(m_mode == Mode::Idle && sketch::showAutoselectAfterSketching());
  updateModeBanner();
  // Finish Edit in Place in the toolbar while a design is edited in place
  // (mitcad#3617).
  updateFinishInPlaceButton();
  // The interactive tool changed where no hook of its own reports it (a
  // sketch opened on the plane Create Sketch waited for, Esc there): a
  // tutorial's guide step hears of it once this input is handled
  // (mitcad#3253).
  if (guideTool() != m_guideTool) {
    noteGuideToolLater();
  }
  // The commands' availability checks share their queries' answers.
  QHash<QString, QJsonValue> memo;
  // Extrude, Revolve and the like ask whether there are regions. None is
  // read while the button is held on the sketch's geometry (mitcad#6624):
  // the answer from before the press stands until the release.
  const QString regionsAsked =
      QString::fromUtf8(compactJson({{QStringLiteral("query"), QStringLiteral("profiles")}}));
  // So it is for a drawing sketch's geometry on the sheet (mitcad#6875).
  const bool held = (m_sketch != nullptr && m_sketch->holdingGeometry()) || sheetSketchHeld();
  if (held && !m_availabilityProfiles.isUndefined()) {
    memo.insert(regionsAsked, m_availabilityProfiles);
  }
  m_queryMemo = &memo;
  struct Reset {
    MainWindow* window;
    ~Reset() {
      window->m_queryMemo = nullptr;
      window->m_updatingAvailability = false;
    }
  } reset{this};
  // A command of several contexts (Command Search, Undo) carries its key of
  // the mode's context (mitcad#720), as isAvailable() enables the others.
  // A drawing sketch open in the Design sketch editor on the sheet
  // (mitcad#6318) is a sketch too: its keys are the sketch's. An open
  // drawing is a context of its own (mitcad#6800).
  const bool sheetSketch = sheetSketchOpen();
  const bool drawing = drawingOpen();
  m_registry->setShortcutContext(m_mode == Mode::Command                 ? unsigned(CommandShortcutContext)
                                 : m_mode == Mode::Sketch || sheetSketch ? unsigned(SketchShortcutContext)
                                 : drawing                               ? unsigned(DrawingShortcutContext)
                                                                         : unsigned(ModelShortcutContext));
  m_registry->setDrawingOpen(drawing);
  // A 3D sketch's drawing tool: its placement keys win over the same keys
  // of the view (Up is Turn View Up's elsewhere; mitcad#1661).
  const bool drawing3d =
      m_mode == Mode::Sketch && m_sketch3d != nullptr && m_sketch3d->isActive() && m_sketch3d->takesPlacementKeys();
  // On the sheet the sketch's keys win over the drawing's own (D is the
  // drawing's Dimension with no sketch open; mitcad#6318).
  m_registry->setShortcutOverlay(drawing3d     ? unsigned(Sketch3dToolShortcutContext)
                                 : sheetSketch ? unsigned(SketchShortcutContext)
                                               : 0u);
  // Show Mesh or Hide Mesh (mitcad#6725), before the reasons in the tooltips.
  syncShowMeshAction();
  syncSimulationResultActions(); // Show Results or Hide Results (mitcad#8158)
  m_updatingAvailability = true;
  m_registry->updateEnabled([this](const CommandDef& def) { return isAvailable(def); });
  m_updatingAvailability = false;
  // Solve's button is Cancel Solve while its study is solved, and the
  // study's Browser row says so (mitcad#6426).
  if (m_ribbon != nullptr) {
    m_ribbon->applyStandIns();
  }
  if (m_controller != nullptr && m_controller->browser() != nullptr) {
    m_controller->browser()->setSimulationWorking(simulationWorkStudy(), simulationWorkText());
  }
  // While held only when a refresh after another command dropped the answer
  // from before the press (refreshSnapshot).
  if (!held || m_availabilityProfiles.isUndefined()) {
    m_availabilityProfiles = memo.value(regionsAsked, QJsonValue(QJsonValue::Undefined));
  }
  // Recent Commands kept visible follows a sketch entered or left with its
  // list (mitcad#4127).
  if (m_recentSearch != nullptr) {
    m_recentSearch->followSketchList();
  }
  // Hide/Show Bodies' text and Fade Bodies' check as the sketch has them,
  // also once it is left (mitcad#3236).
  syncSketchBodyActions();
  // What File › Print prints now, for the UI tests (mitcad#1089).
  logPrintTarget();
  // The card's Create row offers enabled commands only (mitcad#619).
  updateSelectionCreate();
  updateConfirmEnabled();
  updateWindowTitle();
#ifdef MITCAD_MACOS_NATIVE_UI
  if (m_nativeWindow) {
    refreshNativeWindow();
  }
#endif
  m_documentSession->notifyChanged();
}

void MainWindow::trigger(const QString& id) { triggerBy(id, CommandOrigin::Other); }

void MainWindow::triggerBy(const QString& id, CommandOrigin origin) {
  // A tutorial's guide step holds back the commands it does not allow
  // (mitcad#2012): refused and said in its callout, from a key, a button, a
  // menu or the search alike.
  if (m_guide != nullptr && !m_guide->allowsCommand(id)) {
    const CommandDef* refused = m_registry->find(id);
    m_guide->refuseCommand(id, refused != nullptr ? refused->name : id);
    return;
  }
  if (modelBusy() && id != QLatin1String("file.exit")) {
    // An action that reads nothing of the document (Send Feedback,
    // CommandDef::whileModelBusy, mitcad#4673): now, also while a job that
    // does not end holds the model; nothing below, which may read it.
    if (const CommandDef* now = m_registry->find(id);
        now != nullptr && now->whileModelBusy && now->kind == CommandDef::Kind::Action && now->run &&
        m_inPlaceBorrower.isNull()) {
      qInfo().noquote() << QStringLiteral("Command %1 runs while the model computes").arg(id);
      if (m_reports != nullptr) {
        m_reports->noteAction(QStringLiteral("command ") + id);
      }
      now->run();
      return;
    }
    // From the command search (queued) while a job computes: after it.
    // Logged, as the refusals below: a key that started nothing says why
    // (mitcad#2206).
    qInfo().noquote() << QStringLiteral("Command %1 waits until the model is idle").arg(id);
    // Not for what an open drawing projects ahead of a click, nor for its
    // sheet when the command leaves it (mitcad#8169).
    if (drawingOpen()) {
      const CommandDef* waiting = m_registry->find(id);
      m_drawingWorkspace->makeWay(id == QLatin1String("drawing.close") ||
                                  (waiting != nullptr && leavesDrawing(*waiting)));
    }
    whenIdle(this, [this, id, origin] { triggerBy(id, origin); });
    return;
  }
  // Exit must reach closeEvent while a preview owns the document: that
  // handler cancels the job before asking about unsaved changes. Queuing
  // Exit until idle would instead wait for the preview it needs to cancel.
  const CommandDef* def = m_registry->find(id);
  if (def != nullptr && keepsNoChange() && !changesNothing(*def)) {
    refuseReadOnly(id);
    return;
  }
  // The Mode Joints poses nothing (mitcad#5279): Pose Component… says why.
  if (def != nullptr && def->id == QLatin1String("assemble.pose") && !posingRefusal().isEmpty()) {
    qInfo().noquote() << QStringLiteral("Mode: %1 refused at Joints").arg(id);
    showError(posingRefusal());
    return;
  }
  // Another sketch command ends one whose picks apply at once (mitcad#3836:
  // Project), keeping what it applied; then it starts as in the sketch.
  if (def != nullptr && endsPickApplyingCommand(*def) && (!def->enabled || def->enabled())) {
    qDebug().noquote() << QStringLiteral("%1 ends %2").arg(def->name, m_session->def().name);
    m_session->cancel();
    if (m_session) {
      return; // still closing (a job to cancel first)
    }
  }
  if (def == nullptr || !isAvailable(*def)) {
    // A 3D sketch says why a 2D tool does nothing (mitcad#1524), rather
    // than leaving the key or the click unanswered.
    if (const QString refused = (def != nullptr && m_mode == Mode::Sketch) ? sketch3dRefusal(*def) : QString();
        !refused.isEmpty()) {
      showError(tr("%1: %2").arg(def->name, refused));
      qInfo().noquote() << QStringLiteral("3D sketch: %1 refused: %2").arg(def->id, logname::text(refused));
    } else {
      qInfo().noquote() << QStringLiteral("Command %1 not available now").arg(id);
    }
    return;
  }
  // The edits held on Edit Parameters' Form tab (mitcad#6708): applied or
  // discarded before a command that needs the design. Not while a sketch or
  // a panel is open, which lets nothing be applied: they stay held then.
  if (m_mode == Mode::Idle && needsHeldParameters(*def)) {
    bool applied = false;
    if (!settleHeldParameters(&applied)) {
      qInfo().noquote() << QStringLiteral("Command %1 not run: parameter changes are not applied").arg(id);
      return;
    }
    if (applied && (id == QLatin1String("edit.undo") || id == QLatin1String("edit.redo"))) {
      // Undo would take back what was just applied, and there is no Redo.
      qInfo().noquote() << QStringLiteral("Command %1 not run: the parameter changes were applied instead").arg(id);
      return;
    }
    if (applied && !isAvailable(*def)) {
      qInfo().noquote() << QStringLiteral("Command %1 not available now").arg(id);
      return;
    }
  }
  // A tool family's cycle (mitcad#4711) starts its variant through this
  // same path, which records that variant rather than the cycle.
  if (runSketchToolCycle(def->id)) {
    return;
  }
  // What it is for is settled here, before a drawing or the Start page is
  // left for it (mitcad#7828).
  const std::function<bool()> showPlace =
      origin == CommandOrigin::Key && def->placeForKey ? def->placeForKey() : std::function<bool()>();
  if (m_reports != nullptr) {
    m_reports->noteAction(QStringLiteral("command ") + id);
  }
  // Run from anywhere (a key, the toolbar, a menu, the search): among equal
  // matches the command search lists it first (mitcad#1690). Recent
  // Commands' list and its counts for the Most used order (mitcad#3492,
  // mitcad#3803): the starts outside sketch editing, from the ribbon, a
  // menu, a key, the search, the list itself or Repeat; the app's own starts
  // (an edit's double-click, Paste) do not come here. The starts in a 2D or
  // 3D sketch (also over a sketch command's panel) go into the sketch's own
  // (mitcad#4127).
  search::rememberStart(def->id, sketchEditing());
  // Repeat's last command of the environment shown (mitcad#4632): the 3D
  // view's (Create Sketch and the other commands without a panel too) or an
  // open drawing's tool; a sketch's own are remembered as before (below,
  // markSketchTool, rememberStartedCommand).
  rememberRepeatStart(*def);
  // Delete in a 3D sketch removes its own selection (mitcad#1524).
  if (id == QStringLiteral("sketch.delete") && m_mode == Mode::Sketch && m_sketch3d != nullptr &&
      m_sketch3d->isActive()) {
    deleteSketch3dSelection();
    return;
  }
  if (id == QStringLiteral("sketch.construction") && m_mode == Mode::Sketch && m_sketch3d != nullptr &&
      m_sketch3d->isActive()) {
    // Construction (X) converts the selected curves of the 3D sketch, or
    // with none selected or a tool running turns the mode for new geometry
    // over and says so (mitcad#5957). A queued pick reaches the selection
    // first, as for the relations.
    deliverPendingPicks();
    m_messages->commandStarted();
    m_sketch3d->toggleConstruction();
    return;
  }
  // So do Copy, Cut and Paste (mitcad#1661).
  if (m_mode == Mode::Sketch && m_sketch3d != nullptr && m_sketch3d->isActive() && runSketch3dClipboard(id)) {
    return;
  }
  // Point, Line, the arcs and the splines draw in space in a 3D sketch
  // (mitcad#1525).
  if (const sketch::Sketch3dTool tool = sketch::Sketch3dController::toolForCommand(id);
      tool != sketch::Sketch3dTool::None && m_mode == Mode::Sketch && m_sketch3d != nullptr &&
      m_sketch3d->isActive()) {
    m_messages->commandStarted();
    // Offset takes the curves selected before it, as the planar one does
    // (mitcad#6979); a queued pick reaches the selection first.
    QStringList curves;
    if (tool == sketch::Sketch3dTool::Offset) {
      deliverPendingPicks();
      curves = m_sketch3d->editSelection().curves;
    }
    setSelection({});
    m_sketch3d->startTool(tool, curves);
    rememberSketchCommand(id); // the sketch's Repeat (mitcad#2659)
    return;
  }
  // Coincident, Tangent, Equal, Fix, Midpoint and Sketch Dimension apply
  // to a 3D sketch's selection (mitcad#1526).
  if (runSketch3dEdit(id)) {
    return;
  }
  // Mirror, Rectangular Pattern and Circular Pattern open their 3D panels
  // in a 3D sketch (mitcad#4707).
  if (const CommandDef* spatial = sketch3dPatternCommand(id)) {
    deliverPendingPicks(); // a queued pick reaches the selection first
    m_activity->work();
    startFeatureCommand(*spatial);
    return;
  }
  // A command with a panel or a tool is the next command: an error the
  // message band shows gives way to it (mitcad#1042); an action (Undo, a
  // view) leaves it.
  if (def->kind != CommandDef::Kind::Action) {
    m_messages->commandStarted();
  }
  // Another command ends Add To-do's quick entry; the view's go on with it.
  if (!def->duringCommands && def->id != QLatin1String("comment.add")) {
    endQuickTodo();
  }
  // What is written on a page is a step of its own before the command's.
  if (!def->duringCommands) {
    endNotebookPick();
    flushNotebook();
  }
  m_activity->work();
  // A command of the 3D view leads back to the model from a drawing
  // (mitcad#707); the menus' commands (Undo, Save, Export) and the
  // drawing's own tabs' (mitcad#1008) and Edit Parameters (mitcad#1582) do
  // not.
  // The sketch commands of a drawing sketch open in the Design sketch
  // editor on the sheet stay in the drawing (mitcad#5845).
  if (leavesDrawing(*def) && !(def->mode == CommandDef::Mode::Sketch && sheetSketchOpen()) &&
      !leaveDrawing()) {
    return; // the drawing's title block is edited on (mitcad#6417)
  }
  // So does a command of the view from the Start tab (mitcad#1258): a
  // feature, a tool, a ribbon tab's command; the File commands and the
  // menus' others (Open, Import, Undo, Preferences) leave it only when a
  // design opens or something comes in. Fit brings the empty design into
  // view when there is no design tab to return to.
  if (def->kind != CommandDef::Kind::Action ||
      (m_noDesign && def->id == QLatin1String("view.fit")) ||
      (!defaultHome(def->id).isEmpty() && !def->id.startsWith(QLatin1String("file.")))) {
    leaveStartPage();
  }
  // By its key where its button is out of sight: its place first
  // (mitcad#7828: Fixed from the Design workspace).
  if (showPlace && !showPlace()) {
    qInfo().noquote() << QStringLiteral("Command %1 not run: its place is not shown").arg(id);
    return;
  }
  // Each start of a sketch tool counts for the Sketch Palette's Create
  // section (mitcad#1027), kept in the local settings.
  // (a drawing sketch's on the sheet too, mitcad#6318).
  const bool sketching = m_mode == Mode::Sketch || sheetSketchOpen();
  if (sketching && sketch::SketchPalette::isCreateTool(*def)) {
    sketch::countPaletteTool(def->id);
  }
  if (def->kind == CommandDef::Kind::Feature) {
    // Done without its panel when the selection completes it (mitcad#1963).
    if (def->runsAtOnce && def->runsAtOnce()) {
      return;
    }
    // Over the modeling command, which waits set aside (mitcad#2769).
    if (m_mode == Mode::Command && opensOverCommand(*def)) {
      openOverCommand(*def);
      return;
    }
    startFeatureCommand(*def);
  } else if (def->run) {
    // The sketch tool it starts shows checked (markSketchTool).
    m_startingSketchTool = sketching && def->kind == CommandDef::Kind::Tool ? id : QString();
    def->run();
    m_startingSketchTool.clear();
    // An action ran: a guide step waiting for it is done (mitcad#2012).
    if (m_guide != nullptr) {
      m_guide->commandFinished(id, true);
    }
  }
}

void MainWindow::markSketchTool(const QString& toolName) {
  // A tutorial's guide step hears of the tool on (mitcad#3253), once the
  // input that changed it is handled: Rectangle started again from its
  // button stays Rectangle.
  noteGuideToolLater();
  // Repeat waits while the tool runs and offers the sketch's last command
  // once it ends (mitcad#4632), read when the change is done.
  QTimer::singleShot(0, this, [this] { updateRepeatEnabled(); });
  // The command whose run started the tool; none for a tool started
  // otherwise (an edit's double-click, Paste).
  const QString active = toolName.isEmpty() ? QString() : m_startingSketchTool;
  // Started by its command: the sketch's Repeat (mitcad#2659); also when
  // the same tool starts again.
  if (!active.isEmpty()) {
    rememberSketchCommand(active);
  }
  if (active == m_checkedSketchTool) {
    return;
  }
  // Checkable only while checked, so that the menus show no check boxes
  // beside the tools that are off.
  if (QAction* before = m_registry->action(m_checkedSketchTool)) {
    before->setChecked(false);
    before->setCheckable(false);
  }
  m_checkedSketchTool = active;
  if (QAction* now = m_registry->action(active)) {
    now->setCheckable(true);
    now->setChecked(true);
  }
  // Its family's split button and Next and Previous Sketch Tool follow
  // (mitcad#4711).
  noteRunningSketchTool();
}

void MainWindow::startFeatureCommand(const CommandDef& def, const QString& editUid,
                                     const QJsonObject& analysis) {
  if (!readOnlyCommand(def) && refuseReadOnly(editUid.isEmpty() ? def.id : QStringLiteral("editing %1").arg(editUid))) {
    return;
  }
  // From the Browser's or the timeline's menus, which do not come through
  // trigger (mitcad#6708).
  if (m_mode == Mode::Idle && needsHeldParameters(def) && !settleHeldParameters()) {
    return;
  }
  endQuickTodo(); // an edit opened by a double-click too (mitcad#8137)
  endNotebookPick();
  flushNotebook();
  m_messages->commandStarted(); // an edit too (mitcad#1042)
  endTestFlight(QStringLiteral("a command started")); // the view is the panel's (mitcad#6077)
  // A sketch command on the drawing sketch open on the sheet (mitcad#6318)
  // runs there, its panel in the Sketch Palette's place.
  const bool onSheet = editUid.isEmpty() && analysis.isEmpty() && m_mode == Mode::Idle && sheetSketchOpen() &&
                       def.mode == CommandDef::Mode::Sketch && sheetSketchCommand(def.id);
  // Any other panel works in the 3D view: back from a drawing (mitcad#707).
  if (!onSheet && !leaveDrawing()) {
    return;
  }
  // The sketch a feature command leaves (mitcad#1227), shown once its card
  // is placed.
  QString sketchLeft;
  // A panel that runs over the sketch (Add Annotation…, mitcad#5780) keeps
  // it open, as a sketch's own panels do.
  if (m_mode == Mode::Sketch && def.mode == CommandDef::Mode::Model && !runsInOpenSketch(def)) {
    // A feature from sketch mode (Extrude): the sketch is finished first,
    // its selected profiles go to the feature.
    sketchLeft = m_sketch->uid();
    Selection profiles;
    for (const SelectionItem& item : m_selection) {
      if (item.kind == SelectKind::Profile) {
        profiles.append(item);
      }
    }
    if (!finishSketch()) {
      return; // cancelled, or its block refused: the sketch stays open
    }
    m_selection = profiles;
  }
  if (m_mode != Mode::Idle && m_mode != Mode::Sketch) {
    return;
  }
  m_commandInSketch = m_mode == Mode::Sketch || onSheet;
  // What is selected on the sheet, before the panel takes its place.
  const Selection sheetSelection = onSheet ? m_sheetSketch->selection() : Selection();
  if (onSheet) {
    beginSheetCommand();
  } else if (m_commandInSketch) {
    // A sketch tool's own panel (mitcad#6990) keeps its tool, paused.
    if (!m_openingToolPanel) {
      m_sketch->stopTool();
    }
    m_sketch->setPaused(true);
    // A 3D sketch's panel (mitcad#4707: Mirror and the patterns): its tool
    // and source pick end, its view's clicks pick for the panel.
    if (m_sketch3d != nullptr && m_sketch3d->isActive()) {
      m_sketch3d->stopTool();
      m_sketch3d->cancelSourcePick();
      m_sketch3d->setPaused(true);
    }
  }
  // Project's own selection filter context while it runs (mitcad#217).
  beginCommandScope(def);
  const Selection preselection = onSheet                                    ? sheetSelection
                                 : editUid.isEmpty() && analysis.isEmpty() ? m_selection
                                                                           : Selection();
  // New Pattern takes the CAM operations selected in the Browser, whose rows
  // are let go with the selection (mitcad#7227).
  if (def.id == QStringLiteral("make.cam_pattern") && editUid.isEmpty() && analysis.isEmpty() &&
      m_camPatternStart.isEmpty()) {
    m_camPatternStart = camPatternSelection();
  }
  setSelection({});
  // A feature that changes the bodies it picks, on bodies of another
  // component selected before it (mitcad#1634): that component is
  // activated first, as its own undo step; the panel says so.
  const QString preselectionNotice = activateForPreselection(def, preselection);
  if (!onSheet && editUid.isEmpty() && m_mode == Mode::Idle &&
      (def.id == QStringLiteral("solid.extrude") || def.id == QStringLiteral("solid.revolve") ||
       def.id == QStringLiteral("solid.hole")) &&
      !offerAssemblyModeling(QStringLiteral("features"))) {
    endCommandScope();
    setSelection(preselection);
    return;
  }
  m_placementNote.clear(); // what this command places, it says (mitcad#292)
  m_commandEndWarning.clear(); // and what its OK leaves (mitcad#2837)
  m_remarkNote.clear();    // and what its feature's panel pointed out (mitcad#2810)
  endAnnotationPick(); // an annotation's pick waited for ends with it
  closeFolding(QStringLiteral("a command started")); // mitcad#6759
  endImageCalibration(true); // and a calibration of an image reference (mitcad#782)
  m_mode = Mode::Command;
  m_viewer->dropWaitingHighlights(); // a double-clicked feature's faces (mitcad#6402)
  updatePlaneNormals(); // a hovered construction plane's goes (mitcad#6564)
  m_documentSession->cancelBackgroundEvaluation(QStringLiteral("a command")); // mitcad#1267
  if (!m_commandInSketch && !editUid.isEmpty()) {
    // The sketches the edited feature uses are shown for its time
    // (mitcad#546): before the session starts, as its roll-back refreshes
    // the scene.
    beginCommandSketches(editUid, Selection(), def.name);
  }
  // The edited feature's annotations in the view for its time, the other
  // features' left out (mitcad#3248): before the session's roll-back.
  if (!editUid.isEmpty()) {
    beginAnnotationEdit(editUid);
  }
  auto* session = new CommandSession(def, *this, editUid, m_documentSession);
  if (!analysis.isEmpty()) {
    session->editAnalysis(analysis);
  }
  // Started by Repeat: the panel starts from the settings of the command's
  // last OK, its selections empty (mitcad#1686).
  if (editUid.isEmpty() && analysis.isEmpty() && def.id == m_repeatCommand) {
    if (const auto found = m_repeatSettings.constFind(def.id); found != m_repeatSettings.cend()) {
      session->setRepeatSettings(found.value());
    }
  }
  m_repeatCommand.clear();
  // Opened by an analysis' OK (mitcad#8108, openNextCommand).
  if (editUid.isEmpty() && analysis.isEmpty() && !m_startDefinition.isEmpty()) {
    session->setStartDefinition(m_startDefinition);
  }
#ifdef MITCAD_MACOS_NATIVE_UI
  if (m_nativeWindow) {
    m_session = session;
    rememberStartedCommand(def, editUid.isEmpty() && analysis.isEmpty()); // mitcad#2659
    connect(session, &CommandSession::finished, this, &MainWindow::onCommandFinished);
    connect(session, &CommandSession::previewShown, this, &MainWindow::flexSessionPreviewShown);
    connect(session, &CommandSession::editBecameNew, this, &MainWindow::endAnnotationEdit); // mitcad#7314
    session->startAsync(preselection, [this, guarded = QPointer<CommandSession>(session), sketchLeft,
                                       name = def.name](bool started, const QString& error) {
      if (!guarded || m_session != guarded) {
        return;
      }
      if (!started) {
        m_session = nullptr;
        endAnnotationEdit(guarded->editUid()); // mitcad#3248
        guarded->deleteLater();
        m_sketch->setPaused(false);
        if (m_sketch3d != nullptr) {
          m_sketch3d->setPaused(false); // mitcad#4707
        }
        m_mode = m_commandInSketch ? Mode::Sketch : Mode::Idle;
        m_commandInSketch = false;
        endCommandScope();
        showError(error);
        CommandSketches ended = std::exchange(m_commandSketches, CommandSketches());
        refreshScene();
        endCommandSketches(std::move(ended));
        return;
      }
      showStartingSketches(*guarded);
      // The value fields' fx tools use this window's parameters (mitcad#815).
      m_nativeForm = createNativeCommandForm(*guarded, this);
      addParametersButton(*m_nativeForm, guarded->def()); // mitcad#564
      addMeasureHistory(*m_nativeForm, guarded->def());   // mitcad#648
      m_nativeWindow->showInspector(true);
      m_nativeWindow->setInspectorView(m_nativeForm->nativeView(), m_nativeForm->nativeFooterView());
      if (!sketchLeft.isEmpty()) {
        showSketchLeft(sketchLeft, name); // mitcad#1227
      }
      if (!m_nativeFocusInput.isEmpty()) {
        guarded->focusValue(std::exchange(m_nativeFocusInput, QString()));
      } else if (!guarded->startsWithValues() || !guarded->focusFirstValueOnOpen()) {
        m_nativeWindow->focusViewport();
      }
      updateActions();
    });
    return;
  }
#endif
  QString error;
  if (!session->start(preselection, error)) {
    delete session;
    m_mode = m_commandInSketch && !onSheet ? Mode::Sketch : Mode::Idle; // first: whatever fails below
    m_camPatternStart = QJsonObject(); // not for the next New Pattern (mitcad#7227)
    endAnnotationEdit(editUid); // mitcad#3248
    m_sketch->setPaused(false);
    if (m_sketch3d != nullptr) {
      m_sketch3d->setPaused(false); // mitcad#4707
    }
    if (onSheet) {
      m_commandInSketch = false;
      endSheetCommand();
    }
    updateBrowserSketchCurves(SelectFilter()); // mitcad#1978
    m_inputTakesSketchCurves = false;          // mitcad#5841
    endCommandScope();
    showError(error);
    CommandSketches ended = std::exchange(m_commandSketches, CommandSketches());
    endingStep(QStringLiteral("a command that did not start, the scene"), [this] { refreshScene(); });
    endCommandSketches(std::move(ended));
    return;
  }
  try {
    showCommandPanel(session, def, editUid, analysis, onSheet, preselectionNotice, sketchLeft);
  } catch (const std::exception& e) {
    // Its panel is not whole (mitcad#8175): the command is taken away again,
    // the timeline forward, instead of command mode that nothing ends.
    qWarning().noquote() << QStringLiteral("Command %1: its panel did not open: %2")
                                .arg(def.name, logname::text(modelText(e)));
    if (m_panelScroll == m_overPage) {
      m_panelScroll.clear(); // the page of the command under Measure stays
    }
    m_session = session;
    disconnect(session, &CommandSession::finished, this, &MainWindow::onCommandFinished);
    connect(session, &CommandSession::finished, this, &MainWindow::onCommandFinished);
    // Said once the command has ended, so after "Command canceled.": while a
    // job has the model, cancel() only asks for the end, which would close an
    // error of the command shown before it.
    connect(session, &CommandSession::finished, this,
            [this, why = tr("%1 could not be opened: %2").arg(def.name, errorText(e))] { showError(why); });
    session->cancel();
  }
}

void MainWindow::showCommandPanel(CommandSession* session, const CommandDef& def, const QString& editUid,
                                  const QJsonObject& analysis, bool onSheet, const QString& preselectionNotice,
                                  const QString& sketchLeft) {
  // Joint and the other assembly commands on picks selected before them
  // that lie under another component than the active one (mitcad#1864):
  // the question (or the preference) before the panel opens, so that its
  // first preview is made in the component chosen.
  const QString holderNotice = holderForPreselection(*session);
  showStartingSketches(*session);
  m_session = session;
  // An inspection panel's own comb alone over the open sketch (mitcad#5804).
  followSketchCurvatureComb();
  // The panel is the tool on now (mitcad#3253): a sketch's drawing tool
  // before it ended.
  noteGuideTool(QStringLiteral("ended"));
  // The model's last command, or the sketch's (mitcad#2659).
  rememberStartedCommand(def, editUid.isEmpty() && analysis.isEmpty());
  // Measure keeps an explode view shown (mitcad#2328): its bodies placed
  // again now that the session is the window's, whatever its start showed.
  if (def.keepsExplode && explodeDisplayed()) {
    showBodies();
  }
  connect(session, &CommandSession::finished, this, &MainWindow::onCommandFinished);
  // Started from the revealed toolbar panel: the panel stays while this
  // command's panel is open (mitcad#2472).
  keepToolbarPanelFor(*session);
  // Started from the revealed Timeline (a feature edited): the strip stays
  // likewise (mitcad#3663).
  keepTimelineFor(*session);
  // A Flex item's edit session: its handles read the previewed route again
  // (mitcad#1713, owner 14.11.2026).
  connect(session, &CommandSession::previewShown, this, &MainWindow::flexSessionPreviewShown);
  // A mount's edit that goes on as a copy (mitcad#7314): the edited
  // feature's annotations are no longer the view's.
  connect(session, &CommandSession::editBecameNew, this, &MainWindow::endAnnotationEdit);
  // A long panel scrolls rather than squeezing its rows or growing the
  // window.
  // The panel built and shown, with the actions updated after it: logged
  // with MITCAD_LOG_TIMING, as an edit's other steps on the window's
  // thread (mitcad#5714).
  ScopedTiming panelTiming("command panel");
  panelTiming.setDetail(def.name);
  auto* scroll = new QScrollArea;
  scroll->setWidgetResizable(true);
  scroll->setFrameShape(QFrame::NoFrame);
  scroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  keepUnscrolledSideways(scroll); // mitcad#1825
  CommandPanel* panel = session->createPanel(scroll);
  scroll->setWidget(panel);
  testStep(QStringLiteral("panel"));
  addParametersButton(*panel, def); // mitcad#564
  addTabsButton(*panel);
  addSettingsButton(*panel, def);   // mitcad#5827
  addGuideButton(*panel, def);      // mitcad#4943
  addResultRowsTab(*panel);         // mitcad#7579
  panel->logTitleRow();
  addMeasureHistory(*panel, def);   // mitcad#648
  addManufacturingCheck(*panel, def); // mitcad#7292
  addComponentOptions(*panel, def); // mitcad#2778
  if (!preselectionNotice.isEmpty()) {
    session->setActivationNotice(preselectionNotice); // mitcad#1634
  } else if (!holderNotice.isEmpty()) {
    session->setActivationNotice(holderNotice); // mitcad#1864
  }
  if (m_floating != nullptr && !onSheet) {
    // The card's material shows through; a changed panel resizes the card.
    scroll->viewport()->setAutoFillBackground(false);
    panel->setAutoFillBackground(false);
    m_floating->watchContent(panel);
  }
  // Its places are logged again when it scrolls, for UI tests (a low
  // window, such as the 1024x768 desktop of a Windows test).
  connect(scroll->verticalScrollBar(), &QScrollBar::valueChanged, panel, [panel] {
    TestSync::singleShot(0, panel, [panel] {
      if (panel->isVisible()) {
        panel->logLayout();
      }
    });
  });
  // OK (Send) and Cancel stay in view under the inputs, which scroll above
  // them (mitcad#655: a long 3D Print panel in the Floating card).
  auto* page = new QWidget;
  auto* pageBox = new QVBoxLayout(page);
  const QMargins margins = panel->layout() != nullptr ? panel->layout()->contentsMargins() : QMargins();
  pageBox->setContentsMargins(margins.left(), 0, margins.right(), margins.bottom());
  pageBox->setSpacing(0);
  pageBox->addWidget(scroll, 1);
  addPanelTabs(*panel, *page);
  if (QWidget* buttons = panel->takeButtons()) {
    pageBox->addWidget(buttons);
  }
  m_panelScroll = page;
  // A third button's own keys work wherever the keyboard is in the window,
  // as Enter does (mitcad#7113); they go with the panel.
  if (QAction* keys = panel->okThenKeys()) {
    addAction(keys);
  }
  if (onSheet) {
    showSheetCommandPage(page, panel);
  } else {
    if (m_floating != nullptr) {
      page->setAutoFillBackground(false);
    }
    m_commandPages->addWidget(page);
    m_commandPages->setCurrentWidget(page);
    // The Docked Command dock closed: shown for the panel, its inputs and OK
    // and Cancel in sight (mitcad#2857, GitHub mitcad/Mitcad#918).
    revealCommandDock(def.name);
  }
  if (!sketchLeft.isEmpty()) {
    showSketchLeft(sketchLeft, def.name); // mitcad#1227
  }
  // Beside a sketch tool's own panel its fields in the view have the
  // keyboard (mitcad#6990).
  if (!m_openingToolPanel && (!session->startsWithValues() || !session->focusFirstValueOnOpen())) {
    if (onSheet) {
      m_drawingWorkspace->sheetWidget()->setFocus(Qt::OtherFocusReason);
    } else {
      m_viewer->setFocus();
    }
  }
  updateActions();
}

const CommandDef* MainWindow::editorOf(const QString& uid, QString* name) const {
  const CommandRegistry::FeatureEditor editor =
      m_registry->featureEditor(uid, [this](const QJsonObject& request) { return queryObject(request); });
  if (!editor.failure.isEmpty()) {
    qWarning().noquote() << QStringLiteral("Editor of %1: not read: %2").arg(uid, logname::text(editor.failure));
    return nullptr;
  }
  if (name != nullptr) {
    *name = editor.name;
  }
  return editor.command;
}

// A feature whose definition the model did not give: no panel opens, blank
// or of a guessed command, and the notice is not the one of a feature
// without a panel (mitcad#8058).
void MainWindow::showFeatureNotRead(const QString& uid, const QString& failure) {
  qWarning().noquote() << QStringLiteral("Edit of %1: not read: %2").arg(uid, logname::text(failure));
  showError(tr("This feature could not be read, so it was not opened for editing. The design was not changed."));
}

void MainWindow::editFeature(const QString& uid) {
  if (m_mode != Mode::Idle) {
    showHint(tr("Finish the command or the sketch first."));
    return;
  }
  if (!settleHeldParameters()) { // mitcad#6708
    return;
  }
  if (!leaveDrawing()) { // a feature is edited in the 3D view (mitcad#707)
    return;
  }
  // Its type from the snapshot (mitcad#5910): the feature query wrote out a
  // whole sketch's definition only for it (a dense drawing's 50 192
  // entities, on the double-click into sketch mode). A feature the
  // snapshot does not have yet is asked of the model.
  QString type;
  if (const DocumentSnapshot::Feature* known = m_snapshot.feature(uid)) {
    type = known->type;
  } else {
    try {
      const QJsonObject feature =
          queryObject({{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), uid}});
      type = feature.value(QStringLiteral("type")).toString();
    } catch (const std::exception& error) {
      showFeatureNotRead(uid, modelText(error));
      return;
    }
  }
  // A feature of a linked design changes only with its file: where to
  // change it, with Open Linked Design (mitcad#1416). A derived part is
  // this design's own (the options a linked design is inserted with): its
  // panel (mitcad#1812).
  if (const DocumentSnapshot::Feature* entry = m_snapshot.feature(uid)) {
    const DocumentSnapshot::Component* owner = m_snapshot.component(entry->component);
    // A component of a design linked with its components is that design's
    // (mitcad#2209); the notice names both, and Edit in Place makes that
    // component active in the linked design (mitcad#3894).
    const DocumentSnapshot::Component* inner = nullptr;
    if (owner != nullptr && !owner->linkedIn.isEmpty()) {
      inner = owner;
      owner = m_snapshot.component(owner->linkedIn);
    }
    if (owner != nullptr && owner->linked && !owner->library && type != QStringLiteral("derived_part")) {
      // The owner known by its uid (mitcad#3617): two components linking
      // one file are never told apart by a name.
      if (inner != nullptr) {
        showLinkedNotice(owner->name, owner->link, owner->uid,
                         inner->name.isEmpty() ? m_snapshot.componentName(inner->uid) : inner->name, inner->uid);
      } else {
        showLinkedNotice(owner->name, owner->link, owner->uid);
      }
      return;
    }
  }
  // A planar or a 3D sketch (mitcad#1524) opens in sketch mode.
  if (type == QStringLiteral("sketch") || type == QStringLiteral("spatial_sketch")) {
    editSketch(uid);
    return;
  }
  // A Form's cage is edited in Edit Form (mitcad#1757).
  if (type == QStringLiteral("form")) {
    editForm(uid);
    return;
  }
  const CommandRegistry::FeatureEditor editor =
      m_registry->featureEditor(uid, [this](const QJsonObject& request) { return queryObject(request); });
  if (!editor.failure.isEmpty()) {
    showFeatureNotRead(uid, editor.failure);
    return;
  }
  if (editor.command == nullptr) {
    // Inputs Mitcad's panels do not have yet (U4) would be lost: said in
    // plain words, not as an error, with what can be done (mitcad#1812);
    // with what the panel does not hold where its command says
    // (CommandDef::editRefusal, mitcad#1885: a joint on fixed geometry).
    const QString why = editor.refusal;
    // Edit Parameters only for a feature that has a value there: a step such
    // as Flatten Board has none to change.
    bool values = true;
    try {
      values = featureHasValues(
          readParameterLocations(queryObject({{QStringLiteral("query"), QStringLiteral("parameter_locations")}})), uid);
    } catch (const std::exception&) {
      values = true; // not known: offered, as the table opens for any feature
    }
    qInfo().noquote() << QStringLiteral("Edit of %1 (%2): no edit panel%3%4")
                             .arg(uid, type,
                                  why.isEmpty() ? QString()
                                                : QStringLiteral(" (") + logname::text(why) + QLatin1Char(')'),
                                  values ? QStringLiteral("; Edit Parameters offered") : QString());
    if (!values) {
      showStatus(why.isEmpty() ? tr("This feature has no edit panel yet.")
                               : tr("Its panel cannot edit this feature: %1").arg(why),
                 NoticeLevel::Information);
      return;
    }
    showActionStatus(why.isEmpty()
                         ? tr("This feature has no edit panel yet. Its values can be changed in Edit Parameters.")
                         : tr("Its panel cannot edit this feature: %1 Its values can be changed in Edit Parameters.")
                               .arg(why),
                     NoticeLevel::Information, tr("Edit Parameters"), [this] { openParameterTable(); });
    return;
  }
  startFeatureCommand(*editor.command, uid);
}

void MainWindow::editAnalysis(const QString& name) {
  if (m_mode != Mode::Idle) {
    return;
  }
  const QJsonObject analysis = m_snapshot.analysis(name);
  // Each type in its command's panel: Section Analysis, Print Analysis
  // (mitcad#620), Draft Analysis (mitcad#2166).
  const QString type = analysis.value(QStringLiteral("type")).toString();
  const QString command = type == QStringLiteral("section") ? QStringLiteral("inspect.section")
                          : type == QStringLiteral("print") ? QStringLiteral("inspect.print_analysis")
                          : type == QStringLiteral("draft") ? QStringLiteral("inspect.draft_analysis")
                          // mitcad#2240
                          : type == QStringLiteral("point_cloud_deviation") ? QStringLiteral("inspect.point_cloud_deviation")
                          // mitcad#2518
                          : type == QStringLiteral("min_radius") ? QStringLiteral("inspect.min_radius")
                          // mitcad#2519
                          : type == QStringLiteral("minimum_distance") ? QStringLiteral("inspect.minimum_distance")
                          // mitcad#2638
                          : type == QStringLiteral("accessibility") ? QStringLiteral("inspect.accessibility_analysis")
                          // The surface quality analyses (mitcad#2517).
                          : isSurfaceAnalysis(type) ? surfaceAnalysisCommand(type)
                          // An interference check, run again (mitcad#2664).
                          : type == QStringLiteral("interference") ? QStringLiteral("inspect.interference")
                          // mitcad#2639
                          : type == QStringLiteral("thickness") ? QStringLiteral("inspect.thickness_analysis")
                          // mitcad#3636
                          : type == QStringLiteral("curvature_comb") ? QStringLiteral("inspect.curvature_comb")
                          // mitcad#3867
                          : type == QStringLiteral("symmetry") ? QStringLiteral("inspect.symmetry_check")
                          // mitcad#5960
                          : type == QStringLiteral("surface_type") ? QStringLiteral("inspect.surface_type_analysis")
                          // mitcad#7237
                          : type == QStringLiteral("tolerance_stack") ? QStringLiteral("inspect.tolerance_stack")
                          // Checked again (mitcad#7292).
                          : type == QStringLiteral("manufacturing") ? QStringLiteral("inspect.manufacturing_check")
                                                            : QString();
  const CommandDef* def = command.isEmpty() ? nullptr : m_registry->find(command);
  if (analysis.isEmpty() || def == nullptr) {
    return;
  }
  startFeatureCommand(*def, QString(), analysis);
}

void MainWindow::editInstead(const QString& uid, const QString& input) {
  // Not inside the running command's own call: it goes first.
  whenIdle(this, [this, uid, input] {
#ifdef MITCAD_MACOS_NATIVE_UI
    if (m_nativeWindow && m_session) {
      connect(m_session, &CommandSession::finished, this, [this, uid, input] {
        QTimer::singleShot(0, this, [this, uid, input] { editInstead(uid, input); });
      });
      m_session->cancel();
      return;
    }
    if (m_nativeWindow) {
      m_nativeFocusInput = input;
    }
#endif
    if (m_session) {
      m_session->cancel();
    }
    editFeature(uid);
#ifdef MITCAD_MACOS_NATIVE_UI
    if (m_nativeWindow && !m_session) {
      m_nativeFocusInput.clear();
    }
#endif
    if (m_session && m_session->isEditing()) {
      m_session->focusValue(input);
    }
  });
}

void MainWindow::editFeatureThen(const QString& uid, std::function<void(bool committed)> finished) {
  // As startCommand: the panel's end tells (onCommandFinished); no panel,
  // no edit.
  if (m_mode != Mode::Idle || m_session) {
    if (finished) {
      finished(false);
    }
    return;
  }
  m_commandFinished = std::move(finished);
  editFeature(uid);
  if (!m_session && m_commandFinished) {
    std::exchange(m_commandFinished, nullptr)(false);
  }
}

void MainWindow::startCommand(const QString& id, const Selection& preselection,
                              std::function<void(bool committed)> finished) {
  const CommandDef* def = m_registry->find(id);
  if (def == nullptr || def->kind != CommandDef::Kind::Feature || m_mode != Mode::Idle) {
    if (finished) {
      finished(false);
    }
    return;
  }
  setSelection(preselection);
  if (!isAvailable(*def)) {
    if (finished) {
      finished(false);
    }
    return;
  }
  m_commandFinished = std::move(finished);
  startFeatureCommand(*def);
  if (!m_session && m_commandFinished) {
    std::exchange(m_commandFinished, nullptr)(false);
  }
}

bool MainWindow::openToolPanel(const QString& id, std::function<void(bool committed)> finished) {
  const CommandDef* def = m_registry->find(id);
  if (def == nullptr || def->kind != CommandDef::Kind::Feature || m_mode != Mode::Sketch || m_session ||
      asynchronousCommands() || !isAvailable(*def)) {
    return false;
  }
  m_commandFinished = std::move(finished);
  m_openingToolPanel = true;
  startFeatureCommand(*def);
  m_openingToolPanel = false;
  if (!m_session) {
    m_commandFinished = nullptr; // nothing opened, nothing ends
    return false;
  }
  return true;
}

void MainWindow::setToolPanelInput(const QString& input, const QString& text) {
  if (m_mode == Mode::Command && m_session) {
    m_session->choose(input, text);
  }
}

void MainWindow::startSketchCommand(const QString& sketch, const QString& id) {
  const CommandDef* def = m_registry->find(id);
  if (def == nullptr || def->kind != CommandDef::Kind::Feature || def->mode != CommandDef::Mode::Sketch) {
    return;
  }
  // The planar sketch open in sketch mode, no 3D sketch.
  const auto open = [this, &sketch] {
    return m_mode == Mode::Sketch && m_sketch->isActive() && m_sketch->uid() == sketch &&
           (m_sketch3d == nullptr || !m_sketch3d->isActive());
  };
  // Opened as its timeline double-click opens it (mitcad#4799: the menus'
  // Project Sketch Again started its command through startCommand, which
  // starts nothing once sketch mode is open, so no panel came).
  if (!open()) {
    if (m_mode != Mode::Idle) {
      showError(tr("%1: finish what is open first.").arg(def->name));
      return;
    }
    editFeature(sketch);
    if (!open()) {
      // A linked design's sketch and the like: editFeature said why.
      qDebug().noquote() << QStringLiteral("%1 not started: %2 did not open in sketch mode").arg(def->name, sketch);
      return;
    }
  }
  if (!isAvailable(*def)) {
    showError(tr("%1 is not available in this sketch.").arg(def->name));
    qDebug().noquote() << QStringLiteral("%1 not started in %2: not available").arg(def->name, sketch);
    return;
  }
  setSelection({});
  startFeatureCommand(*def);
  qDebug().noquote() << QStringLiteral("%1 started in %2 (%3) from a menu")
                            .arg(def->name, sketch, m_sketch->model().name);
}

bool MainWindow::offersCommand(const QString& id, const Selection& items) const {
  const CommandDef* def = m_registry->find(id);
  return def != nullptr && def->kind == CommandDef::Kind::Feature && def->offeredAtTop && m_mode == Mode::Idle &&
         isAvailable(*def) && def->offeredAtTop(items);
}

bool MainWindow::chooseInCommand(const QString& command, const QString& input, const QString& value) {
  if (m_mode != Mode::Command || !m_session || m_session->def().id != command) {
    return false;
  }
  return m_session->choose(input, value);
}

bool MainWindow::confirmCommand(const QString& command) {
  if (m_mode != Mode::Command || !m_session || m_session->def().id != command) {
    return false;
  }
  return m_session->commit();
}

void MainWindow::chooseFileInCommand(const QString& input, const QString& title, const QString& filter) {
  if (m_mode != Mode::Command || !m_session) {
    return;
  }
  // The dialog runs the window's events: the command can end meanwhile.
  const QString command = m_session->def().id;
  const QString name = m_session->def().name;
  const QString path = dialogOpenFileName(this, title, dialogFolder(DialogGroup::Import), filter);
  if (path.isEmpty()) {
    return;
  }
  rememberDialogFolder(DialogGroup::Import, path);
  qDebug().noquote() << QStringLiteral("%1 file chosen: %2").arg(name, logname::file(QFileInfo(path).fileName()));
  if (!chooseInCommand(command, input, QDir::toNativeSeparators(path))) {
    qInfo().noquote() << QStringLiteral("%1: the file chosen was not taken").arg(name);
  }
}

void MainWindow::onCommandFinished(bool committed) {
  clearNativeCommandContinuation();
#ifdef MITCAD_MACOS_NATIVE_UI
  if (m_nativeWindow) {
    m_nativeWindow->setInspectorView(nullptr);
    // A control may still be dispatching the action that finished this
    // command. Release its presenter on the following event-loop turn.
    const std::shared_ptr<NativeCommandForm> form(m_nativeForm.release());
    QTimer::singleShot(0, this, [form] {});
  }
#endif
  CommandSession* session = m_session;
  m_session = nullptr;
  // Each step that asks the model or the view also when one before it failed
  // (mitcad#8175): the panel goes and the keys work again.
  const auto step = [](const char* what, const auto& run) {
    endingStep(QStringLiteral("a command closed, %1").arg(QLatin1String(what)), run);
  };
  step("its checks", [this] { endManufacturingCheck(); }); // the places its list painted (mitcad#7292)
  // A drag of its handle ends with it (mitcad#3662).
  m_sectionState.following = false;
  m_sectionState.dragEnded = false;
  if (m_sectionState.held) {
    // Its last answer never came (mitcad#7137): not the frame that waited
    // for it, but the section shown now, unless the refresh cuts it first.
    m_sectionState.held.reset();
    m_documentSession->whenIdle(this, [this] { cutDraggedToPlane(); });
  }
  // The edit's annotation scope ends with it (mitcad#3248): the model view
  // as before, drawn again with the refresh below.
  if (session != nullptr && session->isEditing() && session->editUid() == m_annotationEdit) {
    m_annotationEdit.clear();
    m_annotationsBeforeEdit = QJsonArray();
  }
  // A Shift + click on OK that added its feature: the same command again
  // once this one has closed (mitcad#2670).
  const QString again = committed && session != nullptr && session->startsAgain() ? session->def().id : QString();
  // The command that follows an analysis kept (mitcad#8108).
  const std::optional<CommandDef::Next> next =
      committed && session != nullptr ? session->opensNext() : std::nullopt;
  // The panel's tool went off with OK or Cancel (mitcad#3253), before
  // anything else reports the window's tool (a step done here updates the
  // actions, which would report it as ended).
  noteGuideTool(committed ? QStringLiteral("commit") : QStringLiteral("cancel"));
  // A guide step waiting for this command's OK is done (mitcad#2012).
  if (m_guide != nullptr && session != nullptr) {
    m_guide->commandFinished(session->def().id, committed);
    // A held OK and its release were this panel's (mitcad#3862).
    m_guide->panelClosed(session->def().id, committed);
  }
  // A new feature's OK: what a Repeat of its command starts from
  // (mitcad#1686). Cancel and edits leave the last OK's.
  if (committed && session != nullptr && session->committedSettings()) {
    m_repeatSettings.insert(session->def().id, *session->committedSettings());
  }
  // OK or Cancel: the panel's errors go with it (mitcad#1621), before its
  // "Done." or "Command canceled." takes the band.
  closeMessageSource(QStringLiteral("command"));
  // An Annotate panel's preview goes with it (mitcad#1097).
  if (!m_annotationPreview.isEmpty()) {
    step("the annotation's preview", [this] { previewAnnotation(QJsonObject()); });
  }
  if (m_overSession && session != m_overSession.data()) {
    // Measure over a command closed (mitcad#2769): the command's panel
    // comes back as it was; its sketches, its callback and the mode stay
    // the command's.
    if (session != nullptr) {
      session->deleteLater();
    }
    if (m_panelScroll) {
      m_panelScroll->deleteLater();
    }
    returnToOverCommand(session != nullptr ? session->def().name : QString());
    return;
  }
  // Back in a 2D sketch, or in a 3D sketch after its Mirror or pattern
  // panel (mitcad#4707), with its own palette.
  const bool in3dSketch = m_sketch3d != nullptr && m_sketch3d->isActive();
  const bool onSheet = m_commandOnSheet; // a drawing sketch's panel (mitcad#6318)
  m_mode = m_commandInSketch && !onSheet && (m_sketch->isActive() || in3dSketch) ? Mode::Sketch : Mode::Idle;
  m_commandInSketch = false;
  if (onSheet) {
    step("the sheet", [this] { endSheetCommand(); });
  }
  m_sketch->setPaused(false);
  if (m_sketch3d != nullptr) {
    m_sketch3d->setPaused(false);
  }
  step("the Browser's curves", [this] { updateBrowserSketchCurves(SelectFilter()); }); // its rows go (mitcad#1978)
  m_inputTakesSketchCurves = false; // construction curves as the refresh below draws them (mitcad#5841)
  // The sketch's selection filter as it was before (mitcad#217).
  step("the selection filter", [this] { endCommandScope(); });
  m_commandPages->setCurrentWidget(m_mode != Mode::Sketch ? m_idlePage
                                   : in3dSketch           ? m_palette3dPage
                                                          : m_palettePage);
  // A Command dock shown for this panel closes again (mitcad#2857); for a
  // Shift + click's same command again and for a command that follows, once
  // that one has started.
  if (again.isEmpty() && !next) {
    endCommandDockReveal();
  }
  if (session != nullptr) {
    session->deleteLater();
  }
  if (m_panelScroll) {
    m_panelScroll->deleteLater();
  }
  // Its sketches go back to their light bulbs (mitcad#546).
  CommandSketches sketches = std::exchange(m_commandSketches, CommandSketches());
  step("the scene", [this] { refreshScene(); });
  step("its sketches", [this, &sketches] { endCommandSketches(std::move(sketches)); });
  // The keys back to the view, also when the panel's own window had them
  // (the floated Command panel, mitcad#2391): a window of this main window
  // gives the activation back; a popup or another application keeps it.
  if (const QWidget* active = QApplication::activeWindow();
      active != nullptr && active != m_viewer->window() && QApplication::activePopupWidget() == nullptr &&
      GlassCard::keyboardHost(active) == GlassCard::keyboardHost(m_viewer)) {
    m_viewer->window()->activateWindow();
    TestInputTime::activated(m_viewer->window());
  }
  if (onSheet && drawingOpen()) {
    m_drawingWorkspace->sheetWidget()->setFocus(Qt::OtherFocusReason);
  } else {
    m_viewer->setFocus();
  }
  // A new component placed beside a part says so rather than "Done."
  // (mitcad#292).
  // What the feature's panel pointed out is information, after it
  // (mitcad#2810: a Combine that leaves the solid geometry unchanged).
  if (committed && !m_remarkNote.isEmpty()) {
    showStatus(m_placementNote.isEmpty() ? m_remarkNote : QStringLiteral("%1 %2").arg(m_placementNote, m_remarkNote),
               NoticeLevel::Information);
  } else {
    showHint(!committed ? tr("Command canceled.")
                        : m_placementNote.isEmpty() ? tr("Done.") : m_placementNote);
  }
  m_placementNote.clear();
  // What the panel's OK kept but cannot be used as it stands, after its
  // "Done." so that does not replace it (mitcad#2837: a CAM setup that
  // cannot be machined yet). Cancel kept nothing.
  if (const QString warning = std::exchange(m_commandEndWarning, QString()); committed && !warning.isEmpty()) {
    showWarning(warning);
  }
  m_remarkNote.clear();
  if (m_commandFinished) {
    std::exchange(m_commandFinished, nullptr)(committed);
  }
  if (!again.isEmpty()) {
    // As Repeat opens it (mitcad#1686): the settings of the OK just done,
    // its picks empty; after the click that ended this one has returned,
    // and once the model is idle (an asynchronous commit's end).
    TestSync::singleShot(0, this, [this, again] {
      if (m_session) {
        return; // another command started meanwhile
      }
      const CommandDef* def = m_registry->find(again);
      qDebug().noquote() << QStringLiteral("%1 again (Shift+click on OK)").arg(def != nullptr ? def->name : again);
      repeatCommand(again);
      if (!m_session) {
        endCommandDockReveal(); // it did not open: the dock as before
      }
    });
  }
  if (next) {
    // After the click that ended this one has returned, as above.
    TestSync::singleShot(0, this, [this, next = *next] { openNextCommand(next); });
  }
}

void MainWindow::confirm() {
  if (m_session) {
    // The panel's animation stops: OK keeps the feature as the panel
    // makes it (mitcad#1790).
    stopAnimation(QStringLiteral("OK"));
    m_session->commit();
    return;
  }
  if (m_mode == Mode::Sketch) {
    if (m_sketch3d != nullptr && m_sketch3d->isActive()) {
      m_sketch3d->confirm(); // a 3D sketch tool's typed values (mitcad#1525)
      return;
    }
    if (m_sketch->confirm()) {
      return;
    }
  }
  // Outside commands and sketches nothing waits for Enter: it repeats the
  // last command (mitcad#1620), as the view's context menu's Repeat does,
  // unless the focus takes Enter itself (a field, a rename, a list) or the
  // command is not available now.
  if (repeatableCommand() && !focusTakesEnter(QApplication::focusWidget())) {
    repeatLastCommand(m_lastCommand, QStringLiteral("Enter"));
  }
}

void MainWindow::repeatLastCommand(const QString& id, const QString& key) {
  const CommandDef* last = m_registry->find(id);
  const QString name = last != nullptr ? last->name : id;
  // `Repeat Extrude (Enter)`, `Repeat Extrude (Space)` by Repeat's own key
  // (mitcad#2052), `Repeat Extrude` from the command search or MCP.
  qDebug().noquote() << (key.isEmpty() ? QStringLiteral("Repeat %1").arg(name)
                                       : QStringLiteral("Repeat %1 (%2)").arg(name, key));
  if (m_reports != nullptr) {
    m_reports->noteAction(QStringLiteral("repeat ") + id);
  }
  repeatCommand(id);
}

void MainWindow::repeatCommand(const QString& id) {
  if (modelBusy()) {
    whenIdle(this, [this, id] { repeatCommand(id); });
    return;
  }
  // Its panel starts from the last OK's settings (startFeatureCommand,
  // mitcad#1686).
  m_repeatCommand = id;
  trigger(id);
  m_repeatCommand.clear();
}

bool MainWindow::repeatableCommand() const {
  // Not in a sketch: there Enter ends a tool's step and, pressed once more,
  // must not start a command (a model command such as Extrude would even
  // finish the sketch first). Nor in an open drawing, whose window mode is
  // Idle too: a model command would close it (mitcad#4632).
  if (m_mode != Mode::Idle || drawingOpen() || m_lastCommand.isEmpty()) {
    return false;
  }
  // Its action is enabled as the command is available (updateActions).
  const QAction* action = m_registry->action(m_lastCommand);
  return action != nullptr && action->isEnabled();
}

const CommandDef* MainWindow::repeatTarget() const {
  const auto available = [this](const QString& id) -> const CommandDef* {
    const CommandDef* last = id.isEmpty() ? nullptr : m_registry->find(id);
    return last != nullptr && isAvailable(*last) ? last : nullptr;
  };
  // An open drawing: its own last tool, never a model command, which would
  // close it; nothing while a drawing tool is on (the Dimension tool stays
  // on for the next dimension until Esc).
  if (drawingOpen()) {
    if (m_mode != Mode::Idle || drawingToolOn()) {
      return nullptr;
    }
    return available(m_lastDrawingCommand);
  }
  // A sketch: the command its context menu offers as Repeat <command>
  // (mitcad#2659), while no 2D tool runs and no value editor is open (a
  // 3D sketch's tool repeatableSketchCommand checks itself).
  if (m_mode == Mode::Sketch) {
    if (m_sketch->isActive() && (m_sketch->tool() != nullptr || m_sketch->valueEditorOpen())) {
      return nullptr;
    }
    return repeatableSketchCommand();
  }
  // The 3D view: the model's last command, with no panel open.
  if (m_mode != Mode::Idle) {
    return nullptr;
  }
  return available(m_lastCommand);
}

void MainWindow::updateRepeatEnabled() {
  const CommandDef* def = m_registry->find(QStringLiteral("edit.repeat"));
  QAction* action = m_registry->action(QStringLiteral("edit.repeat"));
  if (def == nullptr || action == nullptr || !modelReadableNow()) {
    return;
  }
  action->setEnabled(isAvailable(*def));
}

void MainWindow::rememberRepeatStart(const CommandDef& def) {
  RepeatStart start;
  start.id = def.id;
  start.drawingOpen = drawingOpen();
  start.drawingCommand = isDrawingCommand(def);
  start.leavesDrawing = leavesDrawing(def);
  start.sketchEditing = sketchEditing();
  start.sketchCommand = def.mode == CommandDef::Mode::Sketch;
  switch (repeatEnvironmentOf(start)) {
  case RepeatEnvironment::Model:
    if (m_lastCommand != def.id) {
      m_lastCommand = def.id;
      qDebug().noquote() << QStringLiteral("Last command: %1").arg(def.id);
    }
    break;
  case RepeatEnvironment::Drawing:
    if (m_lastDrawingCommand != def.id) {
      m_lastDrawingCommand = def.id;
      qDebug().noquote() << QStringLiteral("Drawing last command: %1").arg(def.id);
    }
    break;
  case RepeatEnvironment::Sketch:
  case RepeatEnvironment::None:
    break;
  }
}

void MainWindow::updateConfirmEnabled() {
  // Enter confirms the open command or the sketch's tool; outside them it
  // repeats the last command, only while the focus does not take Enter
  // itself, which then gets it (mitcad#1620).
  const bool repeat = repeatableCommand() && !focusTakesEnter(QApplication::focusWidget());
  m_confirmAction->setEnabled(m_mode == Mode::Command || m_mode == Mode::Sketch || repeat);
}

bool MainWindow::middleClickAccepts() const {
  if (m_viewWaitRow) {
    return false; // a job that leaves only the view free (ViewWait)
  }
  if (m_session) {
    return true; // the panel's OK, also when it is disabled: the panel says why
  }
  if (m_mode != Mode::Sketch) {
    return false;
  }
  if (m_sketch3d != nullptr && m_sketch3d->isActive()) {
    return m_sketch3d->toolActive();
  }
  return m_sketch->isActive() && (m_sketch->tool() != nullptr || m_sketch->valueEditorOpen());
}

void MainWindow::acceptByMiddleClick() {
  // The state may have changed since the click (connected queued).
  if (!middleClickAccepts()) {
    qDebug() << "Middle click: nothing to accept now";
    return;
  }
  if (m_session) {
    qDebug().noquote() << QStringLiteral("Middle click: OK in %1").arg(m_session->def().name);
    confirm(); // as Enter: the panel's OK
    return;
  }
  // Enter's step in the sketch tool (MainWindow::confirm's sketch branch):
  // a 3D sketch tool's, else the 2D tool's or its value editor's; never the
  // repeat that follows there outside sketches.
  if (m_sketch3d != nullptr && m_sketch3d->isActive()) {
    qDebug() << "Middle click: Enter in the 3D sketch tool";
    m_sketch3d->confirm();
    return;
  }
  qDebug() << "Middle click: Enter in the sketch tool";
  m_sketch->confirm();
}

void MainWindow::cancel() {
  // A component dragged in the view (mitcad#5166): Esc puts it back where
  // the drag found it, before anything else Esc does.
  if (m_drag && m_viewer->cancelOccurrenceDrag()) {
    return;
  }
  if (m_controller->cancelEditing()) {
    return; // a rename in the browser or the timeline
  }
  if (m_projectsPanel != nullptr && m_projectsPanel->cancelEditing()) {
    return; // a name typed in the Projects panel (mitcad#145)
  }
  if (m_quickTodoOn) {
    endQuickTodo(); // Add To-do's quick entry waits for a place (mitcad#8137)
    return;
  }
  if (endNotebookPick()) {
    return; // a page's pin or a Named Place no longer waits for one
  }
  if (m_animation) {
    // An animation that plays stops first (mitcad#1790): a panel's leaves
    // the panel open.
    stopAnimation(QStringLiteral("Esc"));
    return;
  }
  if (m_session && m_flexEdit != nullptr && m_flexEdit->inSession() && m_flexEdit->cancel()) {
    return; // a Flex node's drag, "+" making the item longer, or the node in hand (owner 14.11.2026)
  }
  if (m_session) {
    // The command's own Esc first (mitcad#857: 3D Print's bed face
    // choice: Esc ends the question, nothing sent).
    if (!m_session->escape()) {
      // Its waiting picks go with it: taken after it, they would select in
      // the view (mitcad#7012).
      dropPendingPicks();
      m_session->cancel();
    }
    return;
  }
  if (m_flexEdit != nullptr && m_flexEdit->cancel()) {
    return; // a Flex node's drag, or the node in hand (mitcad#1713)
  }
  if (cancelAnnotationPick()) {
    return; // an annotation's pick no longer waited for
  }
  if (m_mode == Mode::PickPlane) {
    m_mode = Mode::Idle;
    // The curve of the 3D Curves menus goes with its pick (mitcad#7918).
    const QString curve = sketchCurveName();
    m_sketchCurve.clear();
    updateModeBanner(); // the planes' pick order first (mitcad#844)
    inputActivated(SelectFilter());
    updateIdleView();
    updateActions();
    showHint(curve.isEmpty() ? tr("Create Sketch canceled.") : tr("%1 canceled.").arg(curve));
    qDebug() << "Create Sketch cancelled";
    return;
  }
  if (m_mode == Mode::Sketch) {
    // An editor, a drag, the tool and the selection first (a 3D sketch's
    // tool steps back one layer, mitcad#1525); then, with the preference
    // on (mitcad#1623, off by default), the sketch itself.
    const bool drawing = m_sketch3d != nullptr && m_sketch3d->isActive() && m_sketch3d->toolActive();
    const bool stepped = m_sketch3d != nullptr && m_sketch3d->isActive() ? m_sketch3d->cancel() : m_sketch->cancel();
    // A curve of the 3D Curves menus given up before anything was drawn
    // leaves no empty sketch behind (mitcad#7918).
    if ((drawing || (!stepped && m_selection.isEmpty())) && leaveUndrawnSketchCurve()) {
      return;
    }
    if (stepped) {
      return;
    }
    if (!m_selection.isEmpty() || !sketch::escLeavesUnchangedSketch()) {
      dropPendingPicks();
      setSelection({});
      return;
    }
    escapeSketch();
    return;
  }
  if (escapeDrawing()) {
    return; // an open drawing's Esc (mitcad#707)
  }
  // Esc on an idle view with nothing selected finishes Edit in Place
  // (mitcad#2321).
  if (m_inPlaceHolder && m_selection.isEmpty() && m_mode == Mode::Idle) {
    finishEditInPlace();
    return;
  }
  dropPendingPicks();
  clearSelection();
}

void MainWindow::dropPendingPicks() {
  ++m_escapedPicks;
  m_viewer->dropPendingWindow();
  m_viewer->dropSuspendedClicks(); // taken later, they would come after Esc (mitcad#7012)
}

void MainWindow::clearSelection() {
  dropAnnotationHighlight(); // also when nothing else was selected (mitcad#6677)
  setSelection({});
  m_controller->timeline()->setSelectedFeatures({});
}

void MainWindow::makeCommandSearches() {
  if (m_search != nullptr) {
    return;
  }
  // Recent Commands (R) has a window of its own (mitcad#3849): kept visible,
  // it stays open while S opens and closes the command search as before.
  // Made first, so that a lookup by the shared object name finds R's.
  m_recentSearch = new CommandSearch(*m_registry, this);
  m_search = new CommandSearch(*m_registry, this);
  // In a 2D or 3D sketch, also over a sketch command's panel, Recent
  // Commands lists the sketch's own starts (mitcad#4127).
  m_recentSearch->setSketchList([this] { return sketchEditing(); });
  for (CommandSearch* search : {m_recentSearch, m_search}) {
    connect(search, &CommandSearch::chosen, this, &MainWindow::trigger, Qt::QueuedConnection);
    search->setModeHint([this](const CommandDef& def) { return modeHint(def); });
    // A grayed icon's reason in Recent Commands (mitcad#3803).
    search->setUnavailableReason([this](const CommandDef& def) { return unavailableReason(def); });
    // Each result's place on the toolbar or in the menu bar (mitcad#1983).
    search->setMenuCaption(menuCaption);
    // A result's right-click: Add to Quick Access (mitcad#1990), wherever
    // the Qt quick-access group is (createRibbon).
    search->setQuickAccessEntries(!m_nativeUi);
    // And Pin to or Unpin from Navigation Bar (mitcad#3858), the same pins as
    // the toolbar's menus change (MainWindowNavigationBar.cpp).
    if (m_navigationBar != nullptr) {
      search->setNavigationBarPins(
          [this](const QString& id) { return m_navigationBar != nullptr && m_navigationBar->isPinned(id); });
      connect(search, &CommandSearch::navigationBarPinRequested, this, [this](const QString& id, bool wanted) {
        if (m_navigationBar == nullptr) {
          return;
        }
        if (wanted) {
          m_navigationBar->pin(id);
        } else {
          m_navigationBar->unpin(id);
        }
      });
    }
  }
}

void MainWindow::openCommandSearch() {
  // Also while a panel is open (mitcad#564): its commands that run beside
  // the panel are enabled (CommandDef::duringCommands).
#ifdef MITCAD_MACOS_NATIVE_UI
  if (m_nativeWindow) {
    m_nativeWindow->showCommandSearch();
    return;
  }
#endif
  makeCommandSearches();
  m_search->popup(m_viewer->mapToGlobal(m_viewer->rect().center()));
}

void MainWindow::openRecentCommands() {
  // The command search's dialog, centred as it is (mitcad#3492).
  makeCommandSearches();
  m_recentSearch->popupRecent(m_viewer->mapToGlobal(m_viewer->rect().center()));
}

// ---------------------------------------------------------------------------
// Model access

const Document& MainWindow::idleDocument() const {
  // A job in the background gives way (Send to Slicer's bed plan beside a
  // print window, mitcad#1121).
  if (m_documentSession->busy() && !m_documentSession->yieldBackgroundJob()) {
    // The worker's now: the UI thread may only draw what it showed before
    // (docs/architecture.md, "Background computation").
    qCritical() << "The document was read while a job computes it";
    Q_ASSERT_X(false, "MainWindow::idleDocument", "the document was read while a job computes it");
    throw ModelBusy();
  }
  return *m_document;
}

bool MainWindow::runCommand(const QJsonObject& cmd, QJsonObject* result) {
  const QString name = cmd.value(QStringLiteral("cmd")).toString();
  // A job in the background gives way (mitcad#1121); any other is waited
  // for by whoever calls.
  if (m_documentSession->busy() && !m_documentSession->yieldBackgroundJob()) {
    // A call from a timer or a queued signal while a job computes the model
    // (what is known to come so waits: whenIdle): refused, as the model
    // refuses what it cannot do.
    m_lastError = errorText(ModelBusy());
    m_lastModelError = m_lastError;
    m_lastErrorSubject.clear();
    m_lastCancelled = false;
    qWarning().noquote() << QStringLiteral("Command %1 refused: %2").arg(name, logname::text(m_lastError));
    return false;
  }
  // What a refusal is about (mitcad#3715): the command and its target,
  // which the same command's later success puts right, or the command
  // alone when the model could not read it (mitcad#7729); a refusal with a
  // subject of its own (runParameterCommand's) gets no second one.
  const auto refusalSubject = [this, &cmd] {
    return m_nextStatusSubject.isEmpty() ? MessageLog::refusalSubject(cmd, m_lastModelError) : QString();
  };
  // A dialog's preview (runPreviewCommand) shows its refusal itself.
  const auto showRefusal = [this, &name] {
    if (m_previewCommand) {
      qDebug().noquote() << QStringLiteral("Preview %1 refused: %2").arg(name, logname::text(m_lastError));
    } else {
      showError(m_lastError);
    }
  };
  QElapsedTimer timer;
  timer.start();
  QJsonObject answer;
  if (m_reports != nullptr) {
    m_reports->noteAction(QStringLiteral("model ") + name);
  }
  try {
    answer = command(cmd);
  } catch (const ComputationCancelled& cancelled) {
    // Not an error: the model is as it was before the command.
    m_lastError = errorText(cancelled);
    m_lastModelError = m_lastError;
    m_lastErrorSubject.clear();
    m_lastCancelled = true;
    showHint(tr("Computation canceled."));
    qInfo().noquote() << QStringLiteral("Command %1 cancelled").arg(name);
    return false;
  } catch (const rust::Error& error) {
    m_lastError = errorText(error);
    m_lastModelError = modelText(error);
    m_lastErrorSubject = refusalSubject();
    m_lastCancelled = false;
    // A change that moves components off assembly constraints that hold
    // now is asked about once (mitcad#5818): Continue keeps it, Cancel
    // keeps nothing, as a cancelled command.
    QString failed;
    switch (answerConstraintQuestion(cmd, answer, failed)) {
    case ConstraintAnswer::NotAsked:
      showRefusal();
      return false;
    case ConstraintAnswer::Declined:
      m_lastError = tr("Not kept: the change would move components off assembly constraints.");
      m_lastModelError = m_lastError;
      m_lastErrorSubject.clear();
      m_lastCancelled = true;
      return false;
    case ConstraintAnswer::Failed:
      m_lastError = failed;
      showRefusal();
      return false;
    case ConstraintAnswer::Continued:
      break; // kept: as the command's own success below
    }
  } catch (const ModelBusy&) {
    throw;
  } catch (const ReadOnlyError& error) {
    // A read-only window (mitcad#89): nothing changed.
    m_lastError = errorText(error);
    m_lastModelError = modelText(error);
    m_lastErrorSubject = refusalSubject();
    m_lastCancelled = false;
    qInfo().noquote() << QStringLiteral("Read-only: refused %1").arg(name);
    showRefusal();
    return false;
  } catch (const std::exception& error) {
    // Not the model's answer: an internal error (mitcad#62), shown also
    // from a preview, and put right by nothing.
    m_lastError = errorText(error);
    m_lastModelError = modelText(error);
    m_lastErrorSubject.clear();
    m_lastCancelled = false;
    if (m_reports != nullptr) {
      m_reports->internalError(QStringLiteral("model command %1").arg(name), m_lastError);
    }
    showError(m_lastError);
    return false;
  }
  reportRecompute(answer, static_cast<double>(timer.nsecsElapsed()) / 1.0e6);
  // The drawing views' projections it asked for, before the scene and the
  // sheet are drawn again (mitcad#1033).
  for (const QString& line :
       drawings::projectionLines(answer.value(QStringLiteral("projections")).toArray())) {
    qDebug().noquote() << line;
  }
  notePlacement(answer);
  noteKeptParameters(answer); // own parameters kept as user parameters (mitcad#1536)
  noteShownParents(name, answer); // hidden parents shown with what it added (mitcad#1995)
  noteRemarks(name, answer);      // what the feature's panel pointed out (mitcad#2810)
  noteLinkMessages(name, answer); // own values a design linked with options lost (mitcad#4253)
  if (!m_previewCommand) {
    noteInserted(name, answer); // its rows come in folded (mitcad#5418)
  }
  // The same command's earlier refusal on the same target is put right, or
  // one the model could not read on any target (mitcad#3715, mitcad#7729,
  // docs/ui-conventions.md "The message band"): not by a dialog's preview
  // (runPreviewCommand; its OK does it, commandApplied), and in a step of
  // several only once the whole step succeeded.
  if (!m_previewCommand) {
    resolveCommand(cmd);
  }
  // Fit the Sheet found no standard scale at which the view fits its sheet
  // (mitcad#6948): said until an edit of the same view puts it right; in a
  // step of several, whose subjects are put right at its end, without one.
  if (!m_previewCommand &&
      (name == QStringLiteral("add_drawing_view") || name == QStringLiteral("edit_drawing_view"))) {
    for (const QJsonValue& value : answer.value(QStringLiteral("warnings")).toArray()) {
      const QString warning = mitcad::modelMessage(value.toString());
      qInfo().noquote() << QStringLiteral("Drawing view fit: %1").arg(value.toString());
      showSubjectStatus(warning, NoticeLevel::Warning,
                        m_heldResolves != nullptr ? QString() : MessageLog::commandSubject(cmd));
    }
  }
  if (result != nullptr) {
    *result = answer;
  }
  m_activity->work(); // an edit keeps the edit lock active (mitcad#89)
  return true;
}

void MainWindow::notePlacement(const QJsonObject& result) {
  const QString warning = result.value(QStringLiteral("placement_warning")).toString();
  if (warning.isEmpty()) {
    return;
  }
  // Shown now, and again when the command's panel closes (onCommandFinished).
  m_placementNote = warning;
  showHint(warning);
  qInfo().noquote() << QStringLiteral("Placement warning: %1").arg(logname::text(warning));
}

void MainWindow::noteKeptParameters(const QJsonObject& result) {
  // A feature's (`slot`); a sketch dimension's (`dimension`) the sketch
  // says itself (SketchController::noteKeptParameters).
  QStringList moved;
  for (const QJsonValue& value : result.value(QStringLiteral("user_parameters")).toArray()) {
    const QJsonObject kept = value.toObject();
    if (!kept.contains(QStringLiteral("slot"))) {
      continue;
    }
    // "Slot extent.distance: depth kept as a user parameter, now d3", for
    // UI tests.
    qDebug().noquote() << QStringLiteral("Slot %1: %2 kept as a user parameter, now %3")
                              .arg(kept.value(QStringLiteral("slot")).toString(),
                                   kept.value(QStringLiteral("name")).toString(),
                                   kept.value(QStringLiteral("parameter")).toString());
    moved << kept.value(QStringLiteral("name")).toString();
  }
  if (moved.isEmpty()) {
    return;
  }
  // In plain words (mitcad#1612).
  const QStringList notes = shownTexts(result, QStringLiteral("notes"), QStringLiteral("note_messages"));
  // The model's words, shown now and again when the command's panel closes
  // (onCommandFinished), after a placement warning.
  QString note = notes.join(QStringLiteral("; "));
  if (!note.isEmpty() && !note.endsWith(QLatin1Char('.'))) {
    note += QLatin1Char('.');
  }
  m_placementNote = m_placementNote.isEmpty() ? note : QStringLiteral("%1 %2").arg(m_placementNote, note);
  showHint(m_placementNote);
  qInfo().noquote() << QStringLiteral("Feature notice: %1").arg(logname::text(note));
}

void MainWindow::noteInserted(const QString& command, const QJsonObject& result) {
  if (command != QStringLiteral("insert_component")) {
    return;
  }
  // Grounded as the base (mitcad#5831): said once the insert's own handler
  // has said what it says (Inserted …, dropped in at the origin), so that
  // the band shows it; the history keeps both.
  const QJsonObject grounded = result.value(QStringLiteral("grounded")).toObject();
  if (!grounded.isEmpty()) {
    QTimer::singleShot(0, this, [this, grounded] { showGroundedBase(grounded); });
  }
  if (m_controller == nullptr || m_controller->browser() == nullptr) {
    return;
  }
  m_controller->browser()->foldInserted(result.value(QStringLiteral("occurrence")).toString());
}

void MainWindow::showGroundedBase(const QJsonObject& grounded) {
  const QString name = grounded.value(QStringLiteral("name")).toString();
  if (name.isEmpty()) {
    return;
  }
  // "Grounded as the base: Base:1 (O3)", for the UI tests.
  qInfo().noquote() << QStringLiteral("Grounded as the base: %1 (%2)")
                           .arg(name, grounded.value(QStringLiteral("occurrence")).toString());
  // Information, not a warning: the grounding is intended
  // (docs/ui-conventions.md "3. Messages and severity").
  showStatus(tr("%1 is grounded as the base. To free it, choose Unground in the Browser.").arg(name),
             NoticeLevel::Information);
}

void MainWindow::noteShownParents(const QString& command, const QJsonObject& result) {
  const QJsonArray shown = result.value(QStringLiteral("shown_parents")).toArray();
  const QJsonArray isolated = result.value(QStringLiteral("isolated_added")).toArray();
  if (shown.isEmpty() && isolated.isEmpty()) {
    return;
  }
  // A feature adds a body; the others a component.
  const bool body = command == QStringLiteral("add_feature") ||
                    (command == QStringLiteral("import_file") && !result.contains(QStringLiteral("component")));
  QStringList notes;
  if (!shown.isEmpty()) {
    QStringList names;
    QStringList paths;
    for (const QJsonValue& value : shown) {
      const QJsonObject parent = value.toObject();
      names << parent.value(QStringLiteral("name")).toString();
      paths << parent.value(QStringLiteral("path")).toString();
    }
    // In words (mitcad#1995): which occurrences were hidden, and why they
    // are shown now.
    const QString list = names.join(QStringLiteral(", "));
    if (names.size() == 1) {
      notes << (body ? tr("%1 was hidden; shown so the new body can be seen.").arg(list)
                     : tr("%1 was hidden; shown so the new component can be seen.").arg(list));
    } else {
      notes << (body ? tr("%1 were hidden; shown so the new body can be seen.").arg(list)
                     : tr("%1 were hidden; shown so the new component can be seen.").arg(list));
    }
    // "Hidden parents shown: Fairlead:1 (by create_component)", for the UI
    // tests.
    qInfo().noquote() << QStringLiteral("Hidden parents shown: %1 (by %2)").arg(paths.join(QStringLiteral(", ")), command);
  }
  if (!isolated.isEmpty()) {
    // New content an isolation left out joined it (mitcad#4050): said by
    // its names, the paths in the log line only.
    QStringList names;
    QStringList paths;
    bool bodies = true;
    for (const QJsonValue& value : isolated) {
      const QJsonObject item = value.toObject();
      names << item.value(QStringLiteral("name")).toString();
      paths << item.value(QStringLiteral("path")).toString();
      bodies = bodies && item.contains(QStringLiteral("body"));
    }
    const QString list = names.join(QStringLiteral(", "));
    if (names.size() == 1) {
      notes << (bodies ? tr("%1 was outside the isolation; added to it so the new body can be seen.").arg(list)
                       : tr("%1 was outside the isolation; added to it so the new component can be seen.").arg(list));
    } else {
      notes << (bodies ? tr("%1 were outside the isolation; added to it so the new bodies can be seen.").arg(list)
                       : tr("%1 were outside the isolation; added to it so they can be seen.").arg(list));
    }
    // "Isolation joined: Bracket:1 (by create_component)", for the UI
    // tests.
    qInfo().noquote() << QStringLiteral("Isolation joined: %1 (by %2)").arg(paths.join(QStringLiteral(", ")), command);
  }
  const QString note = notes.join(QLatin1Char(' '));
  m_shownParentsNote = note; // said again with Component from Web's Move (m_webMoveNote)
  if (m_mode == Mode::Command) {
    // Shown now, and again when the command's panel closes
    // (onCommandFinished).
    m_placementNote = m_placementNote.isEmpty() ? note : QStringLiteral("%1 %2").arg(m_placementNote, note);
    showHint(m_placementNote);
  } else {
    showStatus(note, NoticeLevel::Information);
  }
}

void MainWindow::noteRemarks(const QString& command, const QJsonObject& result) {
  // Only what adds or edits a feature: a recompute or an undo repeats no
  // remark (mitcad#2810), and a preview's are its panel's.
  if (command != QStringLiteral("add_feature") && command != QStringLiteral("edit_feature")) {
    return;
  }
  QStringList remarks;
  for (const QJsonValue& value : result.value(QStringLiteral("remarks")).toArray()) {
    const QString remark = mitcad::modelMessage(value.toString());
    if (!remark.isEmpty()) {
      remarks << remark;
    }
  }
  if (remarks.isEmpty()) {
    return;
  }
  // In plain words, information (a Combine that leaves the solid geometry
  // unchanged): shown now and, from a command panel, again when it closes
  // (onCommandFinished) in place of "Done.".
  const QString note = remarks.join(QLatin1Char(' '));
  if (m_mode == Mode::Command) {
    m_remarkNote = note;
  }
  showStatus(note, NoticeLevel::Information);
  // "Feature remark: The tools remove no material, …", for UI tests.
  qInfo().noquote() << QStringLiteral("Feature remark: %1").arg(logname::text(note));
}

bool MainWindow::runCommandStep(const QJsonObject& command, QJsonObject* result) {
  const DocumentSession::AfterCommandScope after(*m_documentSession, DocumentSession::AfterCommand::Step);
  return runCommand(command, result);
}

bool MainWindow::runCommands(const QJsonArray& commands, const QString& label) {
  return runModelCommands(commands, label);
}

bool MainWindow::runCommandsAnswered(const QJsonArray& commands, const QString& label, QJsonObject& last) {
  last = QJsonObject();
  return runModelCommandSteps(commands, label, false, &last);
}

void MainWindow::showSection(const QJsonValue& plane) {
  // Also when the handle was let go before this answer came (endSectionDrag,
  // mitcad#5028).
  const bool dragged = m_sectionState.following || m_sectionState.dragEnded;
  m_sectionState.following = false; // typed, or where a drag ended (mitcad#3662)
  m_sectionState.dragEnded = false;
  settleHeldSectionFrame(plane); // the round that landed before this answer (mitcad#7137)
  // Where a drag ended while the round of a plane it passed still runs
  // (mitcad#4530): the plane dragged to is the section's already, so
  // moveSection would change nothing and that round would land and be
  // drawn first, a full swap of the bodies' clips, caps and hatch beside
  // the final plane's round on a large assembly. It gives way as it would
  // to a typed plane: the final plane's round stops it, and its result is
  // never shown.
  if (dragged && !plane.isNull() && plane == m_section && cutPlane() == m_section && m_sectionWorker != nullptr &&
      m_sectionState.roundPlane != m_section && m_sectionWorker->runs(SectionWorker::Kind::View)) {
    qDebug().noquote() << QStringLiteral("Section round view of a passed plane gives way: the drag ended at %1")
                              .arg(QString::fromUtf8(compactJson(QJsonObject{{QStringLiteral("plane"), plane}})));
    if (startSectionRound()) {
      followSectionStandIn();
      updateActions();
      return;
    }
  }
  moveSection(plane);
}

void MainWindow::showDraggedSection(const QJsonValue& plane) {
  if (!m_sectionState.following) {
    m_sectionState.lastFrame.invalidate(); // a new drag's frames
  }
  m_sectionState.following = !plane.isNull();
  m_sectionState.dragEnded = false;
  settleHeldSectionFrame(plane); // dragged again before the last drag's answer
  moveSection(plane);
}

void MainWindow::moveSection(const QJsonValue& plane) {
  // A drag's newer plane while the section worker clips an older plane of
  // the same drag (mitcad#3662): that round is left to land and is shown,
  // and the newest plane gets the next round then (showSectionRound),
  // instead of each new plane stopping the round before it lands; the
  // view keeps what it shows meanwhile. At most one round runs, and the
  // planes in between are never prepared.
  const bool waits = m_sectionState.following && m_sectionWorker != nullptr && !plane.isNull() &&
                     !m_section.isNull() && cutPlane() == m_section &&
                     m_sectionWorker->runs(SectionWorker::Kind::View);
  const bool passesRound = m_section == m_sectionState.roundPlane; // logged once per round
  const bool wasLate = sectionLate();
  if (setSection(plane)) {
    // From here to the view's update, for its latency line (mitcad#3408).
    if (plane.isNull()) {
      m_sectionState.planeChanged.invalidate();
    } else {
      m_sectionState.planeChanged.start();
    }
    if (!wasLate) {
      m_sectionState.late.start(); // the view is behind from here (mitcad#8164)
    }
    if (waits) {
      if (passesRound) {
        qDebug().noquote() << QStringLiteral("Section round view left to land: the drag's newest plane is cut next");
      }
      followSectionStandIn();
      updateActions();
      return;
    }
    // The bodies clipped at the new plane off the UI thread, shown when
    // they are ready (mitcad#438); at once when nothing needs a clip (the
    // bodies whole, or the clips kept), and what still works for an older
    // plane stops.
    if (!startSectionRound()) {
      if (m_sectionWorker != nullptr) {
        const SectionWorker::Stopped stopped = m_sectionWorker->cancel();
        if (stopped.measure && m_sectionState.measurement) {
          m_sectionState.measurement->posted = false;
        }
      }
      showBodies();
    } else {
      followSectionStandIn();
    }
    updateActions();
  }
}

bool MainWindow::setSection(const QJsonValue& plane) {
  if (plane == m_section) {
    return false;
  }
  m_section = plane;
  qDebug().noquote() << (plane.isNull() ? QStringLiteral("Section analysis off")
                                        : QStringLiteral("Section analysis at %1")
                                              .arg(QString::fromUtf8(compactJson(
                                                  QJsonObject{{QStringLiteral("plane"), plane}}))));
  return true;
}

void MainWindow::followAnalyses() {
  // A shown Curvature Comb on the open sketch's curves, drawn by the
  // sketch (mitcad#5804); none while an inspection panel is open.
  followSketchCurvatureComb();
  if (m_session && m_session->def().inspect) {
    return; // the panel shows its own section until it closes
  }
  // The shown analysis' plane at the marker; none when its plane is gone.
  const QJsonValue plane = m_snapshot.shownAnalysis().value(QStringLiteral("section"));
  setSection(plane.isObject() ? plane : QJsonValue());
  // A shown Print Analysis' overhangs and thin walls (mitcad#620).
  followPrintAnalysis();
}

bool MainWindow::sectionShown() const {
  return m_snapshot.shownAnalysis().value(QStringLiteral("type")).toString() == QStringLiteral("section");
}

bool MainWindow::sketchShown() const {
  // A sketch command's panel puts the window in Mode::Command; the sketch
  // stays on screen (paused), and so do its display options.
  return m_sketch->isActive() && (m_mode == Mode::Sketch || (m_mode == Mode::Command && m_commandInSketch));
}

bool MainWindow::sketchEditing() const {
  return m_mode == Mode::Sketch || (m_mode == Mode::Command && m_commandInSketch && !m_commandOnSheet) ||
         sketchShown() ||
         (m_sketch3d != nullptr && m_sketch3d->isActive());
}

QJsonValue MainWindow::cutPlane() const {
  if (!sketchShown() || !m_sketch->hideAbove()) {
    return m_section;
  }
  const geometry::Frame& frame = m_sketch->model().frame;
  const gp_Dir normal = frame.normal();
  return QJsonObject{{QStringLiteral("origin"), QJsonArray{frame.origin.X(), frame.origin.Y(), frame.origin.Z()}},
                     {QStringLiteral("normal"), QJsonArray{normal.X(), normal.Y(), normal.Z()}}};
}

void MainWindow::showSectionCapsOf(const std::vector<BodyDisplay>& bodies, bool preview) {
  showSectionCaps(bodies, preview);
}

QJsonValue MainWindow::sectionCutPlane() const { return cutPlane(); }

void MainWindow::showSectionCaps(const std::vector<BodyDisplay>& bodies, bool preview) {
  const QJsonValue cut = cutPlane();
  if (cut.isNull()) {
    m_viewer->setSectionCaps({}, gp_Ax3());
    // For UI tests: the caps gone (the bodies whole again).
    if (!m_loggedCaps.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Section caps: none");
    }
    m_loggedCaps.clear();
    return;
  }
  // The plane in design coordinates (Section Analysis gives it as an origin
  // and a normal; Hide Above Sketch's is the sketch's, whose axes the
  // hatch follows).
  const QJsonObject plane = cut.toObject();
  const gp_Pnt origin = pointOf(plane.value(QStringLiteral("origin")));
  const gp_Vec normal = vectorOf(plane.value(QStringLiteral("normal")));
  if (normal.Magnitude() < 1e-12) {
    m_viewer->setSectionCaps({}, gp_Ax3());
    return;
  }
  const gp_Dir n(normal);
  gp_Ax3 axes(origin, n);
  if (cut != m_section) {
    const geometry::Frame& frame = m_sketch->model().frame;
    axes = gp_Ax3(frame.origin, frame.normal(), frame.x_axis);
  }
  // The caps: the clipped bodies' faces in the plane, but not those the
  // shape the clip cut has there too (a sketch on a body's face), from what
  // each body drawn says of its clip (BodyDisplay::sectioned and uncut), a
  // preview's alike (mitcad#943), without reading the document. One
  // compound per component, in the component's timeline colour
  // (mitcad#382); the root's keep the default colour. The caps a section
  // round worked out with its clips (BodyDisplay::caps, mitcad#3086) are
  // taken as they are, with their area and hatch: the UI thread only puts
  // them together. Those of a clip made here (Hide Above Sketch) and a
  // feature preview's are worked out here.
  struct Group {
    TopoDS_Compound faces;
    TopoDS_Compound hatch;         // the bodies' hatches at 45 degrees
    TopoDS_Compound mirroredHatch; // and at 135
    bool hatched = true;           // every body of it came with its hatch
  };
  std::map<int, Group> groups;
  BRep_Builder builder;
  int count = 0;
  double area = 0.0;
  const bool sectionPlane = cut == m_section;
  // One spacing for every cap (mitcad#5023): the design's shown bodies'
  // (showBodies, a View round), not this list's own (a preview's tools
  // and new bodies), measured here only when none was yet.
  const double spacing = m_sectionHatchSpacing > 0.0 ? m_sectionHatchSpacing : sectionHatchSpacingOf(bodies);
  const QHash<QString, int> colours = componentColorIndices(m_snapshot.components);
  for (const BodyDisplay& body : bodies) {
    if (!body.sectioned || !body.shape) {
      continue; // not cut
    }
    const bool kept = sectionPlane && body.caps &&
                      sameTransformation(body.caps->placement.Transformation(), body.placement.Transformation());
    // A round's caps hatched at another spacing (the bodies shown changed
    // since, and with them the box): hatched again here once, and kept so
    // with the clip for the next drawing.
    std::shared_ptr<const SectionCaps> keptCaps = kept ? body.caps : nullptr;
    if (keptCaps && !sameHatchSpacing(keptCaps->spacing, spacing)) {
      keptCaps = rehatchedCaps(*keptCaps, axes, spacing);
      for (SectionClip& clip : m_sectionState.clips) {
        if (clip.caps == body.caps) {
          clip.caps = keptCaps;
        }
      }
    }
    const std::vector<TopoDS_Face> worked =
        kept ? std::vector<TopoDS_Face>()
             : sectionCapFaces(body.shape->occt(), body.uncut ? body.uncut->occt() : TopoDS_Shape(), body.placement,
                               origin, n);
    const std::vector<TopoDS_Face>& faces = kept ? body.caps->faces : worked;
    if (faces.empty()) {
      continue;
    }
    const int colour = colours.value(QString::fromStdString(body.component), -1);
    auto group = groups.find(colour);
    if (group == groups.end()) {
      group = groups.emplace(colour, Group()).first;
      builder.MakeCompound(group->second.faces);
      builder.MakeCompound(group->second.hatch);
      builder.MakeCompound(group->second.mirroredHatch);
    }
    for (const TopoDS_Face& face : faces) {
      builder.Add(group->second.faces, face.Moved(body.placement));
      ++count;
    }
    if (keptCaps) {
      area += keptCaps->area;
      if (!keptCaps->hatch.IsNull()) {
        builder.Add(group->second.hatch, keptCaps->hatch);
      }
      if (!keptCaps->mirroredHatch.IsNull()) {
        builder.Add(group->second.mirroredHatch, keptCaps->mirroredHatch);
      }
    } else {
      area += facesArea(faces);
      group->second.hatched = false;
    }
  }
  std::vector<OcctViewer::SectionCap> caps;
  for (const auto& [colour, group] : groups) {
    OcctViewer::SectionCap cap;
    cap.faces = group.faces;
    // By the view's background, as the view's other roles (mitcad#3134).
    cap.color = colour >= 0 ? componentColor(colour, m_viewer->backgroundDark()) : QColor();
    cap.hatchSpacing = spacing;
    if (group.hatched) {
      // The direction the group's place gives it (OcctViewer::setSectionCaps).
      const TopoDS_Compound& lines = caps.size() % 2 == 1 ? group.mirroredHatch : group.hatch;
      cap.hatch = TopExp_Explorer(lines, TopAbs_EDGE).More() ? TopoDS_Shape(lines) : TopoDS_Shape();
    }
    caps.push_back(cap);
  }
  m_viewer->setSectionCaps(caps, axes, std::any_of(bodies.begin(), bodies.end(), [](const BodyDisplay& body) {
    return body.sectioned;
  }));
  // With their area (mm²), and "(preview)" for a feature preview's bodies
  // with its clips (mitcad#943). Not while the bodies show the clips of an
  // older plane until their round lands (mitcad#3086).
  if (m_sectionState.pending && sectionPlane) {
    return;
  }
  const QString logged = QStringLiteral("Section caps: %1 face(s) at %2, area %3%4")
                             .arg(count)
                             .arg(QString::fromUtf8(compactJson(plane)), QString::number(area, 'f', 1),
                                  preview ? QStringLiteral(" (preview)") : QString());
  if (logged != m_loggedCaps) {
    m_loggedCaps = logged;
    qDebug().noquote() << logged;
  }
}

double MainWindow::sectionHatchSpacingOf(const std::vector<BodyDisplay>& bodies) {
  if (!m_hatchBoxes) {
    m_hatchBoxes = std::make_shared<SectionHatchBoxes>();
  }
  // Each body whole (the shape its clip cut), so that the plane does not
  // change the spacing.
  std::vector<std::pair<std::shared_ptr<geometry::Shape>, TopLoc_Location>> shown;
  shown.reserve(bodies.size());
  for (const BodyDisplay& body : bodies) {
    shown.emplace_back(body.uncut ? body.uncut : body.shape, body.placement);
  }
  m_sectionHatchSpacing = m_hatchBoxes->spacing(shown);
  return m_sectionHatchSpacing;
}

void MainWindow::logSketchReach(const std::vector<BodyDisplay>& bodies) {
  if (!sketchShown()) {
    m_loggedReach.clear();
    m_reachBoxes.clear();
    return;
  }
  const geometry::Frame& frame = m_sketch->model().frame;
  const gp_Vec normal(frame.normal());
  QStringList reach;
  // Each placed shape's box once (mitcad#1646): a refresh in sketch mode,
  // as after each dimension added, measured every body of an assembly of
  // hundreds again (0.15 s). Keyed by the shape's data and where it is
  // placed; the boxes of the shapes shown now are kept for the next time.
  QHash<QByteArray, Bnd_Box> boxes;
  for (const BodyDisplay& body : bodies) {
    const TopoDS_Shape placed = body.shape->occt().Moved(body.placement);
    const gp_Trsf trsf = placed.Location().Transformation();
    QByteArray key;
    const void* shapeData = placed.TShape().get();
    key.append(reinterpret_cast<const char*>(&shapeData), sizeof(shapeData));
    for (int row = 1; row <= 3; ++row) {
      for (int column = 1; column <= 4; ++column) {
        const double value = trsf.Value(row, column);
        key.append(reinterpret_cast<const char*>(&value), sizeof(value));
      }
    }
    Bnd_Box box;
    if (const auto known = m_reachBoxes.constFind(key); known != m_reachBoxes.cend()) {
      box = known.value();
    } else {
      BRepBndLib::Add(placed, box, false);
    }
    boxes.insert(key, box);
    if (box.IsVoid()) {
      continue;
    }
    const gp_Pnt low = box.CornerMin();
    const gp_Pnt high = box.CornerMax();
    double front = -1e100;
    for (const double x : {low.X(), high.X()}) {
      for (const double y : {low.Y(), high.Y()}) {
        for (const double z : {low.Z(), high.Z()}) {
          front = std::max(front, gp_Vec(frame.origin, gp_Pnt(x, y, z)).Dot(normal));
        }
      }
    }
    if (std::abs(front) < 0.05) {
      front = 0.0; // no "-0.0"
    }
    reach << QStringLiteral("%1 %2").arg(QString::fromStdString(body.uid)).arg(front, 0, 'f', 1);
  }
  m_reachBoxes = boxes;
  const QString logged = QStringLiteral("In front of the sketch plane: %1").arg(reach.join(QStringLiteral(", ")));
  if (logged != m_loggedReach) {
    m_loggedReach = logged;
    qDebug().noquote() << logged;
  }
}

void MainWindow::flipSection() {
  const QJsonObject shown = m_snapshot.shownAnalysis();
  if (!sectionShown() || !canChangeModel()) {
    return;
  }
  // Its definition with the other side.
  QJsonObject def = shown;
  for (const char* key : {"name", "visible", "section", "error"}) {
    def.remove(QLatin1String(key));
  }
  def.insert(QStringLiteral("flip"), !shown.value(QStringLiteral("flip")).toBool());
  runModelCommand({{QStringLiteral("cmd"), QStringLiteral("edit_analysis")},
                   {QStringLiteral("name"), shown.value(QStringLiteral("name"))},
                   {QStringLiteral("def"), def}});
}

void MainWindow::removeSection() {
  const QString name = m_snapshot.shownAnalysis().value(QStringLiteral("name")).toString();
  if (name.isEmpty() || !sectionShown() || !canChangeModel()) {
    return;
  }
  // Hidden, not deleted: it stays in the browser's Analysis folder.
  runModelCommand({{QStringLiteral("cmd"), QStringLiteral("set_analysis_visible")},
                   {QStringLiteral("name"), name},
                   {QStringLiteral("visible"), false}});
}

TopoDS_Shape MainWindow::analysisShape(const QJsonObject& request) const {
  try {
    return occtShape(idleDocument().analysis_shape(rustStr(compactJson(request))));
  } catch (const std::exception& e) {
    qWarning().noquote() << "Analysis shape not made:" << logname::text(errorText(e));
    return TopoDS_Shape();
  }
}

double MainWindow::pixelSize(const gp_Pnt& point) const {
  // One step up the view from the point, measured on the screen (as the
  // manipulators measure the zoom).
  const QPointF a = m_viewer->toWidgetF(point);
  const QPointF b = m_viewer->toWidgetF(point.Translated(gp_Vec(m_viewer->viewUp())));
  const double pixels = std::hypot(b.x() - a.x(), b.y() - a.y());
  return pixels > 1e-9 ? 1.0 / pixels : std::numeric_limits<double>::quiet_NaN();
}

Qt::KeyboardModifiers MainWindow::pointerModifiers() const { return m_viewer->pointerModifiers(); }

std::optional<gp_Dir> MainWindow::towardViewer(const gp_Pnt& point) const {
  // Towards the eye (a perspective view), else against the view direction.
  const auto& camera = m_viewer->viewCamera();
  if (camera.IsNull()) {
    return std::nullopt;
  }
  const gp_Dir back = camera->Direction().Reversed();
  if (camera->IsOrthographic()) {
    return back;
  }
  const gp_Vec toEye(point, camera->Eye());
  return toEye.Magnitude() > 1e-9 ? gp_Dir(toEye) : back;
}

bool MainWindow::takesFeatures() const {
  return m_session && m_session->activeTakes(SelectKind::Feature);
}

bool MainWindow::takesFeature(const SelectionItem& item) const {
  return m_session && m_session->activeAccepts(item);
}

QJsonValue MainWindow::query(const QJsonObject& request) const {
  // A sketch read once per refresh (m_sketchQueries, mitcad#679); each
  // read of the model logged with MITCAD_LOG_TIMING ("sketch query").
  const bool sketch =
      request.size() == 2 && request.value(QStringLiteral("query")).toString() == QStringLiteral("sketch");
  const QString uid = sketch ? request.value(QStringLiteral("uid")).toString() : QString();
  if (sketch && m_sketchQueries) {
    const auto known = m_sketchQueries->constFind(uid);
    if (known != m_sketchQueries->cend()) {
      return known.value();
    }
  }
  // While the actions are updated, their availability checks ask the same
  // queries (bodies, profiles) many times of a document that does not
  // change meanwhile: each is answered once (updateActions).
  QString key;
  if (m_queryMemo) {
    key = QString::fromUtf8(compactJson(request));
    const auto memo = m_queryMemo->constFind(key);
    if (memo != m_queryMemo->cend()) {
      if (m_readCount) {
        ++m_readCount->asked[key];
      }
      return memo.value();
    }
  }
  QElapsedTimer readClock;
  readClock.start();
  const auto counted = qScopeGuard([this, &key, &readClock] {
    if (m_readCount) {
      ++m_readCount->asked[key];
      m_readCount->nanoseconds.insert(key, readClock.nsecsElapsed());
    }
  });
  // What the running refresh's snapshot read (mitcad#7018); the joints
  // without their degrees of freedom are that answer with one member more.
  const QString asked = request.value(QStringLiteral("query")).toString();
  if (m_refreshAnswers &&
      (request.size() == 1 || (request.size() == 2 && asked == QStringLiteral("joints") &&
                               request.value(QStringLiteral("dof")).isBool()))) {
    const auto known = m_refreshAnswers->byName.constFind(asked);
    if (known != m_refreshAnswers->byName.cend() && m_refreshAnswers->state &&
        m_refreshAnswers->state == m_documentSession->modelState()) {
      if (m_queryMemo) {
        m_queryMemo->insert(key, known.value());
      }
      return known.value();
    }
  }
  // The regions alone, as the commands' availability asks them: those read
  // with their hashes for the model as it is, the same with one member more
  // (mitcad#6624).
  if (request.size() == 1 && request.value(QStringLiteral("query")).toString() == QStringLiteral("profiles")) {
    if (const std::optional<QueryAnswer> known =
            m_documentSession->keptRead(compactJson(DocumentSession::profilesRead()))) {
      if (m_queryMemo) {
        m_queryMemo->insert(key, known->value);
      }
      return known->value;
    }
  }
  // The profiles with their hashes: kept for the model as it is.
  if (request == DocumentSession::profilesRead()) {
    const QJsonValue profiles = queryAnswer(request).value;
    if (m_queryMemo) {
      m_queryMemo->insert(key, profiles);
    }
    return profiles;
  }
  // A dense sketch's answer too, for its edit (mitcad#6489, prepareSketch):
  // written out, read and parsed again it took the entry a third of a second.
  const QByteArray json = compactJson(request);
  if (sketch) {
    if (const std::optional<QueryAnswer> known = m_documentSession->keptRead(json)) {
      if (m_queryMemo) {
        m_queryMemo->insert(key, known->value);
      }
      return known->value;
    }
  }
  std::optional<ScopedTiming> timing;
  timeQuery(request, timing);
  const QJsonDocument answer = parseJson(idleDocument().query(rustStr(json)));
  const QJsonValue value = answer.isArray() ? QJsonValue(answer.array()) : QJsonValue(answer.object());
  timing.reset();
  if (sketch && value.toObject().value(QStringLiteral("entities")).toArray().size() >=
                    static_cast<qsizetype>(mitcad::sketch::kDenseSketchItems)) {
    // Without its text, which no reader of a sketch compares.
    m_documentSession->keepRead(json, QueryAnswer{value, QByteArray()});
  }
  if (m_queryMemo) {
    m_queryMemo->insert(key, value);
  }
  if (sketch && m_sketchQueries) {
    m_sketchQueries->insert(uid, value);
  }
  return value;
}

QueryAnswer MainWindow::queryAnswer(const QJsonObject& request) const {
  const QByteArray json = compactJson(request);
  // The profiles with their hashes (mitcad#5649), read once for the model
  // as it is: the snapshot and the profiles shown both read them at each
  // refresh, and the job of a roll of the timeline or an edit read them
  // already (DocumentSession::profilesRead).
  const bool kept = request == DocumentSession::profilesRead();
  if (kept) {
    if (const std::optional<QueryAnswer> known = m_documentSession->keptRead(json)) {
      return *known;
    }
  }
  std::optional<ScopedTiming> timing;
  timeQuery(request, timing);
  const QueryAnswer answer = answerOf(idleDocument().query(rustStr(json)));
  timing.reset();
  if (kept) {
    m_documentSession->keepRead(json, answer);
  }
  return answer;
}

void MainWindow::timeQuery(const QJsonObject& request, std::optional<ScopedTiming>& timing) const {
  const QString name = request.value(QStringLiteral("query")).toString();
  if (request.size() == 2 && name == QStringLiteral("sketch")) {
    timing.emplace("sketch query");
    timing->setDetail(request.value(QStringLiteral("uid")).toString());
  } else if (request.size() == 2 && name == QStringLiteral("feature")) {
    // A sketch's whole definition, every entity written out and read
    // again (mitcad#5910): logged, so that a timing test sees a read that
    // only wanted its type or its plane.
    const QString feature = request.value(QStringLiteral("uid")).toString();
    const DocumentSnapshot::Feature* known = m_snapshot.feature(feature);
    if (known != nullptr && known->isAnySketch()) {
      timing.emplace("sketch definition read");
      timing->setDetail(feature);
    }
  } else if (name == QStringLiteral("profiles")) {
    // Each read of the regions from the model on the window's thread
    // (mitcad#6624): a held sketch drag's steps make none, which the UI
    // tests ui-sketch-drag-regions and ui-drawing-sketch-drag-reads count.
    timing.emplace("profiles read");
    timing->setDetail(request.value(QStringLiteral("hashes")).toBool() ? QStringLiteral("with their hashes")
                                                                       : QStringLiteral("without hashes"));
  } else if (name == QStringLiteral("joints") || name == QStringLiteral("joint_dof")) {
    // Whether it takes the degrees of freedom, and whether the commands'
    // availability asked (mitcad#6427: it must not ask for them, as their
    // analysis takes seconds in a large assembly).
    const bool dof = name == QStringLiteral("joint_dof") || request.value(QStringLiteral("dof")).toBool(true);
    timing.emplace("joints query");
    timing->setDetail(QStringLiteral("%1 degrees of freedom%2")
                          .arg(dof ? QStringLiteral("with") : QStringLiteral("without"),
                               m_updatingAvailability ? QStringLiteral(", for the commands' availability") : QString()));
  }
}

// A refusal as a value (mitcad#4144): the shape the app's other wrapped
// refusals take (app/COMMANDS.md, `{"error": {"message"}}`), the model's
// own English words, logged once. A refusal is not memoized: query() throws
// before it stores an answer. ModelBusy and other errors still propagate.
QJsonValue MainWindow::queryOrError(const QJsonObject& request) const {
  try {
    return query(request);
  } catch (const rust::Error& error) {
    const QString message = modelText(error);
    qInfo().noquote() << QStringLiteral("Query %1 refused: %2")
                             .arg(request.value(QStringLiteral("query")).toString(), logname::text(message));
    return QJsonObject{{QStringLiteral("error"), QJsonObject{{QStringLiteral("message"), message}}}};
  }
}

// While a job computes the model, the unit the window last read with the
// document's structure (its snapshot): the document is the worker's then
// (docs/architecture.md, "Background computation"). A value box closed by
// Enter while a preview computes gives its value the unit (mitcad#888);
// the read refused would have given millimetres in any design.
QString MainWindow::lengthUnit() const {
  if (modelBusy()) {
    return m_snapshot.lengthUnit;
  }
  return CommandContext::lengthUnit();
}

// The unit with the display of lengths (mitcad#3252), from the snapshot
// while a job computes, as lengthUnit.
LengthFormat MainWindow::lengthFormat() const {
  if (modelBusy()) {
    return LengthFormat{m_snapshot.lengthUnit, m_snapshot.lengthDisplay};
  }
  return CommandContext::lengthFormat();
}

// As lengthUnit: what the window last read while a job computes
// (mitcad#3401).
QJsonObject MainWindow::documentUnits() const {
  if (modelBusy()) {
    return m_snapshot.units;
  }
  return CommandContext::documentUnits();
}

int MainWindow::undoDepth() const {
  return query({{QStringLiteral("query"), QStringLiteral("document")}})
      .toObject()
      .value(QStringLiteral("undo_depth"))
      .toInt();
}

UndoSteps MainWindow::undoSteps() { return undoSteps(undoDepth()); }

UndoSteps MainWindow::undoSteps(int start) {
  return UndoSteps(
      start, [this](const QJsonObject& command) { return runCommand(command); }, [this] { return undoDepth(); },
      [this] { return m_lastCancelled; });
}

int MainWindow::takeBack(const UndoSteps& steps) {
  const QString error = m_lastError;
  const QString modelError = m_lastModelError;
  const QString errorSubject = m_lastErrorSubject;
  const bool cancelled = m_lastCancelled;
  const int undone = steps.rollBack();
  m_lastError = error;
  m_lastModelError = modelError;
  m_lastErrorSubject = errorSubject;
  m_lastCancelled = cancelled;
  return undone;
}

std::shared_ptr<geometry::Shape> MainWindow::bodyShape(const QString& uid) const {
  return idleDocument().body_shape(utf8(uid));
}

void MainWindow::clearModelPreview() {
  // Computes nothing: no job (and none may run now).
  if (m_documentSession->busy() && !m_documentSession->yieldRuntimeJob()) {
    throw ModelBusy();
  }
  m_document->clear_preview();
}

// As the view draws them: a stand-in of the interactive tier while there
// is one (framework/DisplayMeshes, mitcad#635).
std::shared_ptr<geometry::Shape> MainWindow::previewBodyShape(const std::string& uid) const {
  return displayShape(idleDocument().preview_body_shape(uid));
}

std::shared_ptr<geometry::Shape> MainWindow::previewToolShape() const {
  return displayShape(idleDocument().preview_tool_shape());
}

std::shared_ptr<geometry::Shape> MainWindow::previewRemovedShape(std::size_t index) const {
  return displayShape(idleDocument().preview_removed_shape(index));
}

bool MainWindow::refinePreviewDisplay(const std::vector<std::shared_ptr<geometry::Shape>>& bodies, QObject* context,
                                      std::function<void(bool)> done) {
  if (bodies.empty() || modelBusy()) {
    return false;
  }
  // Off the UI thread, as previews are (mitcad#634).
  if (asynchronousPreviews()) {
    return m_documentSession->refineDisplayAsync(bodies, context,
        [done = std::move(done)](const DocumentSession::AsyncResult& result) {
          if (done) { done(result.succeeded()); }
        });
  }
  bool refined = false;
  try {
    refined = m_documentSession->refineDisplay(bodies);
  } catch (const std::exception& error) {
    qWarning().noquote() << QStringLiteral("Preview refinement failed: %1").arg(logname::text(errorText(error)));
  }
  if (done) {
    done(refined);
  }
  return true;
}

QStringList MainWindow::bodyUids() const {
  QStringList uids;
  for (const QJsonValue& value : queryArray(QStringLiteral("bodies"))) {
    uids << value.toObject().value(QStringLiteral("uid")).toString();
  }
  return uids;
}

bool MainWindow::reportRecompute(const QJsonObject& result, double milliseconds) {
  // Recompute All's run (mitcad#2864): its summary in the band and the
  // history too; taken by this report, so no later command's.
  const bool summaryWanted = std::exchange(m_recomputeSummaryWanted, false);
  const QString error = result.value(QStringLiteral("error")).toString();
  if (!error.isEmpty()) {
    // In plain words, its places painted while the pointer is over it
    // (mitcad#1612: the model's `error_notice`; its `error` keeps the
    // names and coordinates for agents and the log).
    const QJsonObject notice = result.value(QStringLiteral("error_notice")).toObject();
    const QString message = notice.value(QStringLiteral("message")).toString();
    const QString feature = notice.value(QStringLiteral("target")).toString();
    qDebug().noquote() << QStringLiteral("Recompute failed: %1").arg(logname::text(error));
    showFeatureStatus(tr("Recompute failed: %1").arg(message.isEmpty() ? userText(error) : message),
                      NoticeLevel::Error, feature);
    return false;
  }
  const int recomputed = result.value(QStringLiteral("recomputed")).toInt();
  setErrorStyleSheet(m_statusLabel, QString());
  m_statusIsHint = true;
  // Information, without an icon of its own (mitcad#1040).
  m_statusLevel = NoticeLevel::Information;
  // About no feature: a feature's places go with its message (mitcad#1609).
  m_statusFeature.clear();
  m_statusPlaces = QJsonArray(); // and a message's own (mitcad#3273)
  updateStatusNoticeHover();
  if (m_statusIcon != nullptr) {
    m_statusIcon->clear();
    m_statusIcon->hide();
  }
  m_statusLabel->setText(tr("Recomputed %n feature(s) in %1 ms", nullptr, recomputed)
                             .arg(milliseconds, 0, 'f', 1));
  qDebug().noquote() << m_statusLabel->text();
  if (summaryWanted && m_messages != nullptr) {
    // An explicit recompute (mitcad#2864): the same count and time in the
    // Floating band and in the history of either layout, a hint as the
    // Docked line shows it (no icon). The band's rules keep their order: a
    // warning or an error shown, or a message whose button waits for its
    // answer, stays, and the summary goes to the history only. A run that
    // evaluated no feature says so too.
    m_messages->post(m_statusLabel->text(), NoticeLevel::Hint);
  }
  // The drawings of an older design file whose views now keep the bodies
  // they showed (mitcad#1293): one information each, in the history too.
  for (const QJsonValue& value : result.value(QStringLiteral("notices")).toArray()) {
    const QJsonObject notice = value.toObject();
    if (notice.value(QStringLiteral("level")).toString() == QStringLiteral("info")) {
      const QString message = notice.value(QStringLiteral("message")).toString();
      qInfo().noquote() << QStringLiteral("Drawing pinned: %1").arg(logname::text(message));
      showStatus(message, NoticeLevel::Information);
    }
  }
  return true;
}

// The sketches' entity shapes read once for a loop over many items
// (m_sketchShapes); the outermost batch clears them at its end.
struct MainWindow::SketchShapeBatch {
  explicit SketchShapeBatch(const MainWindow& window) : m_window(window), m_outer(!window.m_sketchShapes) {
    if (m_outer) {
      m_window.m_sketchShapes.emplace();
    }
  }
  ~SketchShapeBatch() {
    if (m_outer) {
      m_window.m_sketchShapes.reset();
    }
  }
  SketchShapeBatch(const SketchShapeBatch&) = delete;
  SketchShapeBatch& operator=(const SketchShapeBatch&) = delete;

private:
  const MainWindow& m_window;
  bool m_outer;
};

std::shared_ptr<void> MainWindow::itemShapeBatch() const { return std::make_shared<SketchShapeBatch>(*this); }

std::optional<TopoDS_Shape> MainWindow::shownWholeSketch(const QString& uid, const QString& occurrence) const {
  // Drawn whole at that occurrence (or in its own place) by the last
  // showSketches, at the placement it has now and the document's revision
  // then (mitcad#5335, mitcad#5833).
  const auto shown = m_sketchDisplayWhole.constFind(uid);
  if (m_sketchDisplayRevision < 0 || shown == m_sketchDisplayWhole.cend() || shown->occurrence != occurrence) {
    return std::nullopt;
  }
  if (!occurrence.isEmpty()) {
    const auto placement = m_placements.constFind(occurrence);
    if (placement == m_placements.cend() || !sameTransformation(placement.value(), shown->placement)) {
      return std::nullopt;
    }
  }
  if (documentRevision() != m_sketchDisplayRevision) {
    return std::nullopt;
  }
  // Its entities' shapes as the view draws them: a component's placed by
  // the occurrence already (showSketches moved them there).
  TopoDS_Compound compound;
  BRep_Builder builder;
  builder.MakeCompound(compound);
  for (const SketchEntityDisplay& entity : m_sketchDisplay) {
    if (entity.sketch == uid && entity.occurrence == occurrence && !entity.shape.IsNull()) {
      builder.Add(compound, entity.shape);
    }
  }
  return TopoDS_Shape(compound);
}

// Each sketch's `sketch` query answered once while it lives
// (m_sketchQueries, mitcad#679); the outermost one clears them at its end.
struct MainWindow::SketchQueryMemo {
  explicit SketchQueryMemo(const MainWindow& window) : m_window(window), m_outer(!window.m_sketchQueries) {
    if (m_outer) {
      m_window.m_sketchQueries.emplace();
    }
  }
  ~SketchQueryMemo() {
    if (m_outer) {
      m_window.m_sketchQueries.reset();
    }
  }
  SketchQueryMemo(const SketchQueryMemo&) = delete;
  SketchQueryMemo& operator=(const SketchQueryMemo&) = delete;

private:
  const MainWindow& m_window;
  bool m_outer;
};

TopoDS_Shape MainWindow::itemShape(const SelectionItem& item) const {
  // A saved input kept as saved (mitcad#4669): nothing in the view.
  if (isKeptInput(item)) {
    return TopoDS_Shape();
  }
  // Of a component that the design places nowhere (mitcad#8216): nothing in
  // the view. A feature's faces may be on a body that went into another
  // component (below).
  const bool unplaced = !m_snapshot.isPlaced(item.owner);
  if (unplaced && item.kind != SelectKind::Feature) {
    return TopoDS_Shape();
  }
  // A joint's origin on a part's mount frame (mitcad#1885): its triad where
  // the model resolves it through the occurrence path, in the design.
  if (isMountFrame(item)) {
    try {
      QJsonObject request{{QStringLiteral("query"), QStringLiteral("joint_frame")},
                          {QStringLiteral("geometry"), item.reference()}};
      if (!item.occurrence.isEmpty()) {
        request.insert(QStringLiteral("occurrence"), item.occurrence);
      }
      const QJsonObject frame = queryObject(request);
      const QJsonObject datum{{QStringLiteral("type"), QStringLiteral("plane")},
                              {QStringLiteral("origin"), frame.value(QStringLiteral("origin"))},
                              {QStringLiteral("x_axis"), frame.value(QStringLiteral("x_axis"))},
                              {QStringLiteral("y_axis"), frame.value(QStringLiteral("y_axis"))},
                              {QStringLiteral("normal"), frame.value(QStringLiteral("z_axis"))}};
      return frameTriadShape(datum, kDatumSize / 2.0);
    } catch (const std::exception&) {
      return TopoDS_Shape(); // gone from the model
    }
  }
  if (item.kind == SelectKind::Feature && item.geometry == mountJointGeometry()) {
    return mountJointShape(item);
  }
  // A construction plane or axis kept at a size on the screen (Keep Screen
  // Size, mitcad#4634), as showDatums last drew it: its shape in device
  // pixels, which the view scales about where it is drawn (its highlight
  // too, OcctViewer::screenDatumAnchor).
  if ((item.kind == SelectKind::Plane || item.kind == SelectKind::Axis) && !kOriginDatums.contains(item.owner) &&
      !isFixedPlane(item) && !isFixedAxis(item)) {
    const auto cached = m_browserDatums.constFind(item.owner);
    if (cached != m_browserDatums.cend() && keepsScreenSize(cached.value()) &&
        (item.occurrence.isEmpty() || m_placements.contains(item.occurrence))) {
      return screenDatumShape(cached.value(), item.occurrence, nullptr);
    }
  }
  if (!item.occurrence.isEmpty()) {
    // In the component's coordinates, placed by the occurrence.
    if (!m_placements.contains(item.occurrence)) {
      return TopoDS_Shape(); // the occurrence is gone
    }
    // A component's sketch picked whole, as the view draws it at this
    // occurrence (mitcad#5833): its entities' shapes, placed already, not
    // the sketch read and its entities made again below (0.3 s for a dense
    // drawing inserted into a component's sketch).
    if (item.kind == SelectKind::Sketch) {
      if (const std::optional<TopoDS_Shape> shown = shownWholeSketch(item.owner, item.occurrence)) {
        return *shown;
      }
    }
    if (item.kind != SelectKind::Component) {
      SelectionItem own = item;
      own.occurrence.clear();
      // A component's origin datum in millimetres, as large as the design's
      // own origin is drawn now (mitcad#1748): no zoom-persistent
      // transform is drawn at a component's place.
      const bool originDatum = (item.kind == SelectKind::Plane || item.kind == SelectKind::Axis ||
                                item.kind == SelectKind::Point) &&
                               kOriginDatums.contains(item.owner);
      TopoDS_Shape shape;
      try {
        shape = originDatum ? originDatumShape(queryObject({{QStringLiteral("query"), QStringLiteral("datum")},
                                                            {QStringLiteral("uid"), item.owner}}),
                                               m_originDisplay.style,
                                               originModelSize(gp_Pnt(placementOf(item.occurrence)
                                                                          .Transformation()
                                                                          .TranslationPart())))
                            : itemShape(own);
      } catch (const std::exception&) {
        return TopoDS_Shape(); // gone from the model
      }
      return shape.IsNull() ? shape : shape.Moved(placementOf(item.occurrence));
    }
  }
  try {
    switch (item.kind) {
    case SelectKind::Component: {
      // The bodies the occurrence places, its sub-occurrences' too.
      TopoDS_Compound compound;
      BRep_Builder builder;
      builder.MakeCompound(compound);
      const auto under = [&item](const QString& path) {
        return path == item.occurrence || path.startsWith(item.occurrence + QLatin1Char('/'));
      };
      bool any = false;
      for (const BodyDisplay& body : modelBodies()) {
        if (under(QString::fromStdString(body.occurrence))) {
          builder.Add(compound, body.shape->occt().Moved(body.placement));
          any = true;
        }
      }
      // None shown, hidden with a parent (mitcad#1995): its hidden bodies
      // where they are placed, so that Move finds what it moves and turns
      // it about its middle.
      if (!any) {
        const QJsonArray placed =
            query({{QStringLiteral("query"), QStringLiteral("instances")}, {QStringLiteral("hidden"), true}}).toArray();
        for (const QJsonValue& value : placed) {
          const QJsonObject instance = value.toObject();
          if (!under(pathOf(instance.value(QStringLiteral("path"))))) {
            continue;
          }
          const auto shape = idleDocument().body_shape(utf8(instance.value(QStringLiteral("body")).toString()));
          if (!shape) {
            continue;
          }
          const QJsonArray rows = instance.value(QStringLiteral("transform")).toArray();
          builder.Add(compound, isIdentity(rows) ? shape->occt() : shape->occt().Moved(TopLoc_Location(trsfOf(rows))));
        }
      }
      return compound;
    }
    case SelectKind::Sketch: {
      TopoDS_Compound compound;
      BRep_Builder builder;
      builder.MakeCompound(compound);
      // The entities the view shows of it, while the document is at the
      // revision showSketches read them at (mitcad#5335): the same shapes
      // as below, without the sketch read and every entity's signature
      // made again.
      if (const std::optional<TopoDS_Shape> shown = shownWholeSketch(item.owner, QString())) {
        return *shown;
      }
      // The shapes the view's refresh built for the shown sketch, taken
      // from a copy of its cache (mitcad#4966): a sketch picked whole is not
      // built again entity by entity (a second for a drawing of 50 000).
      SketchShapeCache shown = m_shownSketchShapes.value(item.owner);
      for (const SketchEntityDisplay& entity : sketchDisplay(item.owner, &shown)) { // either kind (mitcad#1524)
        if (!entity.shape.IsNull()) {
          builder.Add(compound, entity.shape);
        }
      }
      return compound;
    }
    case SelectKind::Face:
    case SelectKind::Edge:
    case SelectKind::Vertex: {
      const auto shape = bodyShape(item.owner);
      if (!shape) {
        return TopoDS_Shape();
      }
      const std::string name = utf8(item.name);
      // An opening picked by a free edge: its whole loop (mitcad#1927); a
      // single free edge: the opening's edge nearest its point (mitcad#1955).
      std::vector<int> single;
      if (const auto at = freeEdgePoint(item)) {
        if (const auto edge = freeEdgeAt(*shape, openingOf(item), *at)) {
          single.push_back(*edge);
        }
      }
      const std::vector<int> found = isFreeEdge(item)                 ? single
                                     : isOpeningEdge(item)            ? openingEdges(*shape, openingOf(item))
                                     : item.kind == SelectKind::Face ? shape->find_faces(name)
                                     : item.kind == SelectKind::Edge ? shape->find_edges(name)
                                                                     : shape->find_vertices(name);
      if (found.empty()) {
        return TopoDS_Shape();
      }
      TopoDS_Compound compound;
      BRep_Builder builder;
      builder.MakeCompound(compound);
      for (const int index : found) {
        builder.Add(compound, item.kind == SelectKind::Face   ? TopoDS_Shape(shape->face(index))
                              : item.kind == SelectKind::Edge ? TopoDS_Shape(shape->edge(index))
                                                              : TopoDS_Shape(shape->vertex(index)));
      }
      return compound;
    }
    case SelectKind::Body:
      return occtShape(bodyShape(item.owner));
    case SelectKind::Feature: {
      const auto* feature = m_snapshot.feature(item.owner);
      if (!feature || feature->index >= m_snapshot.marker || !feature->succeeded() || feature->suppressed) {
        return TopoDS_Shape();
      }
      // An Intersection Curve's curve (mitcad#1405), or a Helix Curve's
      // (mitcad#1777), as the view draws it.
      if (feature->makesCurve()) {
        if (unplaced) {
          return TopoDS_Shape();
        }
        const QJsonArray curves = query({{QStringLiteral("query"), QStringLiteral("feature_curves")}}).toArray();
        for (const QJsonValue& value : curves) {
          const QJsonObject curve = value.toObject();
          if (curve.value(QStringLiteral("uid")).toString() == item.owner) {
            return featureCurveShape(curve);
          }
        }
        return TopoDS_Shape();
      }
      // The faces the feature made or changed, on the bodies at the marker,
      // as the model finds them (`feature_faces`): those of its own names,
      // a Move Face's moved faces, which keep theirs (mitcad#531). An
      // appearance that follows the feature paints these same faces
      // (mitcad#5754).
      TopoDS_Compound compound;
      BRep_Builder builder;
      builder.MakeCompound(compound);
      const QJsonObject found =
          queryObject({{QStringLiteral("query"), QStringLiteral("feature_faces")}, {QStringLiteral("uid"), item.owner}});
      for (const QJsonValue& value : found.value(QStringLiteral("bodies")).toArray()) {
        const QJsonObject on = value.toObject();
        const QString body = on.value(QStringLiteral("body")).toString();
        const auto shape = bodyShape(body);
        if (!shape || (unplaced && !m_snapshot.isPlaced(body))) {
          continue;
        }
        // No occurrence of the feature's component places the faces: that of
        // the body's does.
        const TopLoc_Location placed = unplaced ? placementOf(bodyOccurrence(body)) : TopLoc_Location();
        for (const QJsonValue& index : on.value(QStringLiteral("faces")).toArray()) {
          const int face = index.toInt(-1);
          if (face >= 0 && face < shape->face_count()) {
            builder.Add(compound, shape->face(face).Moved(placed));
          }
        }
      }
      return compound;
    }
    case SelectKind::Profile: {
      const std::string sketch = utf8(item.owner);
      const std::string region = utf8(item.name);
      // A sketch on a cylindrical or conical face (mitcad#1768): its region
      // laid onto the face, as the view draws the sketch's profiles
      // (showProfiles), not flat on the face's carrier plane, so that a
      // selected or hovered profile lies where it is extruded (mitcad#1908,
      // GitHub mitcad/Mitcad#362). Null when it cannot be laid there.
      std::optional<mitcad::sketch::SketchSurface> surface;
      try {
        surface = mitcad::sketch::SketchSurface::fromJson(
            query({{QStringLiteral("query"), QStringLiteral("sketch_surface")}, {QStringLiteral("sketch"), item.owner}})
                .toObject()
                .value(QStringLiteral("surface")));
      } catch (const std::exception&) {
        // A sketch just taken back: as the model gives the region.
      }
      // The face built before while the region's pieces, the sketch's
      // frame and its surface stay the same (m_itemProfileFaces,
      // mitcad#2719), else the one the view shows of the region, built from
      // the same (mitcad#6402); the occurrence's placement is applied above.
      const std::string stamp(idleDocument().profile_stamp(sketch, region));
      const QString signature = surface ? surface->signature() : QString();
      const QString key = item.owner + QLatin1Char('|') + item.name;
      return m_itemProfileFaces.face(
          key, stamp, signature, m_currentProfiles.size(),
          [&]() {
            const auto shown = m_profileFaces.constFind(key);
            // The hash showProfiles gives it: a reference of one region is
            // stamped with the `profiles` query's hash of that region.
            const QString hash = surface ? QString::fromStdString(stamp) + QLatin1Char('|') + signature
                                         : QString::fromStdString(stamp);
            return shown != m_profileFaces.cend() && shown->hash == hash ? shown->unplaced : TopoDS_Shape();
          },
          [&]() {
            const TopoDS_Shape flat = occtShape(idleDocument().profile_shape(sketch, region));
            return surface && !flat.IsNull() ? mitcad::sketch::wrappedFace(flat, *surface) : flat;
          });
    }
    case SelectKind::SketchCurve:
    case SelectKind::SketchPoint: {
      if (m_sketchShapes) {
        auto known = m_sketchShapes->find(item.owner);
        if (known == m_sketchShapes->end()) {
          QHash<QString, TopoDS_Shape> shapes;
          SketchShapeCache shown = m_shownSketchShapes.value(item.owner); // as for a whole sketch (mitcad#4966)
          for (const SketchEntityDisplay& entity : sketchDisplay(item.owner, &shown)) {
            if (!shapes.contains(entity.id)) { // the first, as below
              shapes.insert(entity.id, entity.shape);
            }
          }
          known = m_sketchShapes->insert(item.owner, shapes);
        }
        return known->value(item.name);
      }
      SketchShapeCache shown = m_shownSketchShapes.value(item.owner); // as for a whole sketch (mitcad#4966)
      for (const SketchEntityDisplay& entity : sketchDisplay(item.owner, &shown)) {
        if (entity.id == item.name) {
          return entity.shape;
        }
      }
      return TopoDS_Shape();
    }
    case SelectKind::Plane:
      if (isFixedPlane(item)) {
        // A definition's fixed plane, drawn where it lies (mitcad#1137).
        return datumShape(fixedPlaneDatum(item.reference().toObject()), kDatumSize);
      }
      [[fallthrough]];
    case SelectKind::Axis:
    case SelectKind::Point: {
      if (isFixedAxis(item)) {
        // A definition's fixed axis, drawn where it lies (mitcad#6685).
        return datumShape(fixedAxisDatum(item.reference().toObject()), kDatumSize);
      }
      if (const auto at = fixedPointOf(item)) {
        // A place clicked, kept as a point (mitcad#6197).
        return BRepBuilderAPI_MakeVertex(gp_Pnt((*at)[0], (*at)[1], (*at)[2])).Vertex();
      }
      const QJsonObject datum =
          queryObject({{QStringLiteral("query"), QStringLiteral("datum")}, {QStringLiteral("uid"), item.owner}});
      // The design's origin as Preferences draws it, a construction plane
      // or axis at the size its handles set (mitcad#1748) or fitted to what
      // it is made from (mitcad#1827), a coordinate system's triad
      // (mitcad#1775).
      if (const DocumentSnapshot::Feature* feature = m_snapshot.feature(item.owner);
          feature != nullptr && feature->type == QStringLiteral("coordinate_system")) {
        return frameTriadShape(datum, datumDisplaySize(datum) / 2.0);
      }
      return kOriginDatums.contains(item.owner) ? originShape(datum) : drawnDatumShape(datum, datumDisplaySize(datum));
    }
    default:
      return TopoDS_Shape();
    }
  } catch (const std::exception&) {
    return TopoDS_Shape(); // gone from the model
  }
}

// ---------------------------------------------------------------------------
// Model and panels

void MainWindow::recompute() {
  // A job: a busy cursor and then the progress dialog when it takes long.
  {
    const DocumentSession::AfterCommandScope after(*m_documentSession, DocumentSession::AfterCommand::Refresh);
    runCommand({{QStringLiteral("cmd"), QStringLiteral("recompute")}});
  }
  refreshScene();
}

bool MainWindow::keepsSnapshot() const {
  return m_snapshotRead && ((m_sketch != nullptr && m_sketch->refreshingHeldDrag()) || sheetSketchDragStep());
}

bool MainWindow::refreshSnapshot() {
  // A held sketch drag's step changes the edited sketch only, and the
  // timeline marker stands just after it (editSketch): nothing the Browser,
  // the timeline, the commands' states or the view read of the snapshot is
  // made from it, except what is measured on it (the annotations on the
  // open sketch's geometry follow the drag, mitcad#5780). So the last
  // snapshot stays until the release's refresh reads it whole again, with
  // the regions (mitcad#6624). Its key stays too: the Browser and the
  // timeline are not built again meanwhile.
  // Nor does a drawing sketch's step on the sheet (mitcad#6875) change any
  // list of it: `drawings` names the sheets' views, annotations and
  // sketches and says which are hidden, not where their geometry is; the
  // sheet and the sketch on it are read by queries of their own
  // (followDrawing, followSheetSketch). The annotations are measured on the
  // design, never on a drawing's sketch.
  if (keepsSnapshot()) {
    if (!sheetSketchDragStep() && !m_snapshot.measurements.isEmpty()) {
      try {
        m_snapshot.measurements = queryArray(QStringLiteral("measurements"));
      } catch (const std::exception& e) {
        qWarning().noquote() << "Annotations not read:" << logname::text(errorText(e));
      }
    }
    return true;
  }
  m_snapshotRead = false;
  // Another command's refresh while the button is held: the commands ask for
  // the regions again too (updateActions).
  m_availabilityProfiles = QJsonValue(QJsonValue::Undefined);
  try {
    if (m_refreshFrom && m_refreshFrom->reads.snapshot) {
      // Read in the command's job (mitcad#5714, mitcad#6624), taken once.
      m_snapshot = std::move(*m_refreshFrom->reads.snapshot);
      m_refreshFrom->reads.snapshot.reset();
      m_refreshFrom->snapshotTaken = true;
    } else {
      const std::uint64_t unfolds = idleDocument().flat_unfolds();
      m_snapshot = DocumentSnapshot::read(*this);
      // A command's job works out the Flat Patterns it changed
      // (DocumentSession::keepsFlatPatterns): none here, unless the job was
      // cancelled.
      if (const std::uint64_t made = idleDocument().flat_unfolds() - unfolds; made > 0) {
        qDebug().noquote() << QStringLiteral("Flat Patterns unfolded on the window's thread: %1")
                                  .arg(static_cast<qulonglong>(made));
      }
    }
    QHash<QString, QJsonValue> answers = std::exchange(m_snapshot.answers, {});
    if (m_refreshAnswers) {
      m_refreshAnswers = RefreshAnswers{m_documentSession->modelState(), std::move(answers)};
    }
    readCribChanges(false);
    markMissingLinks(); // mitcad#7826
    markChangedLinks(false); // mitcad#8096
    m_snapshotRead = true;
    return true;
  } catch (const std::exception& e) {
    qWarning().noquote() << "Document structure not read:" << logname::text(errorText(e));
    return false;
  }
}

void MainWindow::refreshScene() {
  // Not inside a turn of the event loop that a refresh lets happen (an
  // open showing its design, mitcad#5372): once the step has ended.
  if (BusyTurns::turning()) {
    BusyTurns::afterScope(this, QStringLiteral("refresh scene"), [this] { refreshScene(); });
    return;
  }
  // A recompute, edit, undo or newly opened document can change the
  // geometry behind the same selection reference.
  clearCardReads(); // m_idleMeasurements, and a batch still reading (mitcad#4944)
  // And a feature's inputs, kept by its last build (mitcad#957).
  m_featureInputLines.clear();
  m_browserCurveCache.clear(); // the sketches' curve rows (mitcad#1978)
  m_browserSketchShapes.clear(); // a sketch row's hover (mitcad#4947)
  forgetSketchPlaneTexts(); // what the sketches lie on (mitcad#4296)
  // Cancel Sketch's Redo goes once the canceled edit is not the next Redo
  // (mitcad#4622).
  followCanceledSketchRedo();
  if (refreshHeldSketchDrag()) {
    return; // the release's refresh is a whole one again (mitcad#4899)
  }
  ScopedTiming total("refresh");
  // What a roll's job read for this refresh (mitcad#5714).
  beginRollRefresh();
  const auto rollRefreshed = qScopeGuard([this] { endRollRefresh(); });
  // What the snapshot read, for the rest of this refresh (mitcad#7018).
  m_refreshAnswers.emplace();
  const auto answersGone = qScopeGuard([this] { m_refreshAnswers.reset(); });
  ScopedTiming snapshot("refresh snapshot");
  if (keepsSnapshot()) {
    snapshot.setDetail(QStringLiteral("held drag: the last one kept"));
  }
  const bool snapshotRead = refreshSnapshot();
  snapshot.finish();
  if (snapshotRead) {
    resolveFixedFeatureErrors(); // a failed feature that computes now (mitcad#2181)
  }
  // Play's components shown moved along their joints are shown where they
  // are built again, and the root's policy may change the Mode's ceiling
  // (mitcad#5279).
  clearPlayMotion(QStringLiteral("the design refreshed"));
  followMovementCeiling();
  // The linked designs' files watched (mitcad#1416).
  refreshLinkWatch();
  // The sketch being edited went with another change, such as its
  // component deleted (mitcad#99): sketch mode ends instead of editing
  // what is no longer there.
  if (m_mode == Mode::Sketch && !editingSketchUid().isEmpty() && m_snapshot.feature(editingSketchUid()) == nullptr) {
    qDebug().noquote() << QStringLiteral("Sketch %1 is gone; sketch mode ends").arg(editingSketchUid());
    if (m_session) {
      m_session->discard();
    }
    leaveSketchMode();
  }
  // The Sketch Palette's "On: …" line read again from the snapshot just
  // read (mitcad#5469): a new sketch was not in it when the palette opened,
  // and a plane renamed meanwhile shows its new name.
  if (m_mode == Mode::Sketch && m_palette != nullptr) {
    m_palette->refreshPlaneText();
  }
  // The section of the analysis shown (mitcad#41).
  followAnalyses();
  // The measurement objects shown, as dimensions over the view (mitcad#649).
  followMeasurements();
  // The Make tab's Browser markers follow the design (mitcad#1049).
  updateMakeMarkers();
  // The drawing open over the view follows the model (mitcad#707).
  followDrawing();
  // So does a drawing sketch in the Design sketch editor on the sheet
  // (mitcad#5845).
  followSheetSketch();
  // The image references shown, on their planes (mitcad#782).
  followImageReferences();
  // The point clouds shown (mitcad#2240).
  followPointClouds();
  // The Center of Mass marker where the design's center is (mitcad#1094).
  followCenterOfMass();
  // CAM's setups in the Browser and their toolpaths in the view (mitcad#1013).
  followCam();
  // The comments' pins and the Comments panel (mitcad#1119).
  followComments();
  // The page open beside the view (mitcad#8137).
  followNotebook();
  // The decals shown, on their faces (mitcad#2244).
  followDecals();
  // What is kept by a simulation study's name goes with its study
  // (mitcad#7414).
  followSimulationStudies();
  // The current simulation study's glyphs in the Simulate workspace (mitcad#3881).
  followSimulationGlyphs();
  // The shown study's results: off the view when it is gone, the current
  // study's while they are on (mitcad#5924).
  followSimulationResults();
  // The Explode panel's views and steps (mitcad#2113).
  followExplodePanel();
  // The Folding panel's sheet (mitcad#6759).
  followFolding();
  // The Origin folder and Isolate are the document's (P9).
  m_originShown = m_snapshot.originShown;
  m_isolation = m_snapshot.isolation;
  // The bodies and sketches whose Selectable is off (mitcad#3244): drawn
  // as before, never picked in the view. The sketch being edited stays
  // pickable (a 3D one left out here; the viewer keeps the 2D one itself).
  {
    Selection unselectable = m_snapshot.unselectable;
    const QString editing = editingSketchUid();
    if (!editing.isEmpty()) {
      unselectable.removeIf([&editing](const SelectionItem& item) { return item.owner == editing; });
    }
    m_viewer->setUnselectable(unselectable);
  }
  // View › Show's check marks (mitcad#1287), the design's too.
  syncViewShowChecks();
  // The document's home view (U5), if it has one.
  std::optional<CameraState> home;
  for (const QJsonValue& view : std::as_const(m_snapshot.namedViews)) {
    if (view.toObject().value(QStringLiteral("name")).toString() == QStringLiteral("Home")) {
      home = ViewController::cameraOf(view.toObject());
    }
  }
  m_viewer->setHome(home);
  // The layout grid in the design's length unit (mitcad#1210).
  m_viewController->setLengthUnit(m_snapshot.lengthUnit);
  // The body that stands for the orientation cube as it is now, when it is
  // one of this design's (mitcad#5825, mitcad#6379).
  m_viewController->followCubeBody();
  // The rendered view's light, background, ground and film (mitcad#47).
  m_viewController->setDocumentName(m_filePath.isEmpty() ? QString() : QFileInfo(m_filePath).completeBaseName());
  try {
    m_viewController->setRenderSettings(
        queryObject({{QStringLiteral("query"), QStringLiteral("render_settings")}}),
        m_filePath.isEmpty() ? QString() : QFileInfo(m_filePath).absolutePath());
  } catch (const std::exception& e) {
    qWarning().noquote() << "Render settings not read:" << logname::text(errorText(e));
  }
  // The Render workspace's scene, shots and settings (mitcad#2013).
  refreshRenderWorkspace();
  readPlacements();
  // The warning after a drag goes once its Undo or Reset Pose would no
  // longer put back that drag (mitcad#6028).
  followDragWarning();
  // Everything outside the active component as ghosts (mitcad#420), set
  // before the items are shown, which then take their look at once.
  OcctViewer::ActiveScope scope = activeScopeOf(m_snapshot, editingSketchUid());
  // Edit in Place (mitcad#2353): the assembly around the design faded, as
  // context, the design drawn as usual.
  if (m_inPlaceHolder) {
    scope.context = m_inPlaceOccurrence; // also with a component of the design active
  }
  if (m_inPlaceHolder && !m_inPlaceOccurrence.isEmpty() && !scope.on) {
    scope.on = true;
    scope.outside = QStringList{m_inPlaceOccurrence};
    scope.name = QStringLiteral("the design edited in place");
    scope.normal = kOriginDatums;
    const QString sketch = editingSketchUid();
    if (!sketch.isEmpty()) {
      scope.normal << sketch;
    }
  }
  m_viewer->setActiveScope(scope);
  // The direction of gravity's marker, and a hanging item the model let go
  // (mitcad#1713), before the bodies are shown.
  if (m_gravity != nullptr) {
    m_gravity->reload();
  }

  // The event loop turns between the parts below where a step that lets it
  // (an open, mitcad#5372, BusyTurns.hpp) has run for a while; elsewhere
  // these points do nothing. A part's time below includes its turns.
  BusyTurns::turnIfDue();
  // The parts' times for an open's line (mitcad#4561), whether or not the
  // steps' timing is logged.
  QElapsedTimer part;
  part.start();
  ScopedTiming bodies("refresh bodies");
  showBodies();
  bodies.finish();
  m_refreshTimes.bodies = part.restart();
  BusyTurns::turnIfDue();
  ScopedTiming sketches("refresh sketches");
  // From here on the refresh changes no model: each sketch it shows, sketch
  // mode's reload and the selection kept read it once (mitcad#679).
  std::optional<SketchQueryMemo> sketchQueries(std::in_place, *this);
  takeRollSketchAnswers(); // (mitcad#5714)
  ScopedTiming profiles("refresh profiles");
  showProfiles();
  refreshAutoselect();
  profiles.finish();
  BusyTurns::turnIfDue();
  m_refreshTimes.profiles = part.restart();
  ScopedTiming entities("refresh sketch entities");
  showSketches();
  // What it built again and kept (mitcad#4813): "F1 2 of 9 built, held
  // drag: 4 of other sketches kept".
  entities.setDetail(m_sketchEntitiesBuilt);
  entities.finish();
  m_commandSketchesDrawn = true; // with the command's sketches (mitcad#5397)
  BusyTurns::turnIfDue();
  m_refreshTimes.sketches = part.restart();
  ScopedTiming datums("refresh datums");
  showDatums();
  datums.finish();
  BusyTurns::turnIfDue();
  m_refreshTimes.datums = part.restart();
  // Not the sketch enterSketch has just loaded for this refresh, from the
  // same read (mitcad#5335).
  if (m_sketch->isActive() && !m_sketchJustLoaded) {
    m_sketch->reload();
  }
  m_sketchJustLoaded = false;
  if (m_sketch3d != nullptr && m_sketch3d->isActive()) {
    m_sketch3d->reload(); // mitcad#1524
    logSketch3dEntities(); // what a tool drew, where a click picks it (mitcad#1525)
  }
  logEditedSketchPlace(); // its curves and its dimensions at one place (mitcad#6125)
  if (m_flexEdit != nullptr && m_flexEdit->isActive()) {
    m_flexEdit->reload(); // the handles follow the item (mitcad#1713)
  }
  sketches.finish();

  BusyTurns::turnIfDue();
  ScopedTiming browser("refresh browser");
  part.restart();
  m_controller->refresh(m_snapshot);
  browser.finish();
  m_refreshTimes.browser = part.elapsed();
  BusyTurns::turnIfDue();
  ScopedTiming actions("refresh actions");
  // Its parts (mitcad#5495, with MITCAD_LOG_TIMING): a dense drawing's
  // entry into sketch mode spent 0.2 s here, 4.5 s on a loaded machine.
  ScopedTiming actionsSelection("refresh actions selection");
  if (m_mode != Mode::Command) {
    // What was selected may be gone (each sketch read once, mitcad#670).
    const SketchShapeBatch batch(*this);
    Selection kept;
    for (const SelectionItem& item : retainCurrentProfiles(m_selection, m_currentProfiles)) {
      if (keepSelected(item)) {
        kept.append(item);
      }
    }
    m_selection = kept;
    // Its parts in the timing line (mitcad#5833): the Browser's and the
    // timeline's selection, the view's highlights and the card; the rest
    // is the pick filter's (its own "activate picking" line) and the
    // command card.
    QElapsedTimer selectionParts;
    selectionParts.start();
    m_controller->showSelection(m_selection);
    const qint64 browserMs = selectionParts.elapsed();
    m_idleHighlightMs = 0;
    m_idleCardMs = 0;
    updateIdleView();
    actionsSelection.setDetail(QStringLiteral("browser %1 ms, highlights %2 ms, card %3 ms")
                                   .arg(browserMs)
                                   .arg(m_idleHighlightMs)
                                   .arg(m_idleCardMs));
  }
  sketchQueries.reset();
  actionsSelection.finish();
  // The part picker's In this design follows the design (mitcad#418).
  if (auto* picker = findChild<PartPicker*>(QString(), Qt::FindDirectChildrenOnly)) {
    picker->designChanged();
  }
  ScopedTiming actionsCommands("refresh actions commands");
  updateActions();
  // Manufacturing Check's panel checks what changed again (mitcad#7292).
  followManufacturingCheck();
  // Loudspeaker Results answer for the design as it is now (mitcad#7998).
  followLoudspeakerResults();
}

// A step of a held sketch drag changes the edited sketch's geometry only, and
// the timeline marker stands just after that sketch (editSketch). The step
// keeps the snapshot (refreshSnapshot, mitcad#6624), so whatever the whole
// refresh makes from it stays as it is until the release: the bodies, the
// datums, the Browser and the timeline, the analyses, CAM, the view's
// settings, the pick filter and every command's availability. Before, a step
// made all of them again, over a third of its time (mitcad#4899, GitHub
// mitcad/Mitcad#1440). Shown here is what the step does change: the sketch's
// curves, sketch mode's model of it, the selection's highlight and card, the
// annotations and comments (they can lie on the sketch's geometry), Undo and
// Redo, and the title's Save and Revert.
bool MainWindow::refreshHeldSketchDrag() {
  if (!m_snapshotRead || m_mode != Mode::Sketch || m_sketch == nullptr || !m_sketch->refreshingHeldDrag() ||
      editingSketchUid() != m_sketch->uid() || m_snapshot.feature(m_sketch->uid()) == nullptr) {
    return false;
  }
  ScopedTiming total("refresh");
  total.setDetail(QStringLiteral("held drag: the edited sketch only"));
  // Nothing below changes the model: each query of the step answered once
  // (the document's, which sketch mode, the title, Undo and Redo ask).
  QHash<QString, QJsonValue> memo;
  QHash<QString, QJsonValue>* const callerMemo = m_queryMemo;
  if (callerMemo == nullptr) {
    m_queryMemo = &memo;
  }
  const auto memoBack = qScopeGuard([this, callerMemo] { m_queryMemo = callerMemo; });
  refreshSnapshot(); // kept; the annotations of a design that has any read
  const bool annotated = !m_snapshot.measurements.isEmpty();
  if (annotated) {
    followMeasurements();
  }
  if (!commentsOf(m_commentsAnswer).comments.isEmpty()) {
    followComments();
  }
  followDragWarning(); // a component's drag is no longer the last change
  {
    ScopedTiming sketches("refresh sketches");
    const SketchQueryMemo sketchQueries(*this); // the sketch read once (mitcad#679)
    ScopedTiming entities("refresh sketch entities");
    showSketches();
    entities.setDetail(m_sketchEntitiesBuilt);
    entities.finish();
    m_sketch->reload();
    logEditedSketchPlace();
    sketches.finish();
    if (!m_selection.isEmpty()) {
      // The selected curves' highlight and measurements follow the drag.
      ScopedTiming selection("refresh actions selection");
      const SketchShapeBatch batch(*this);
      const Selection selected = m_selection; // keepSelected reads the model (mitcad#7748)
      Selection kept;
      for (const SelectionItem& item : selected) {
        if (keepSelected(item)) {
          kept.append(item);
        }
      }
      if (kept != m_selection) {
        m_selection = kept;
        m_controller->showSelection(m_selection);
      }
      updateIdleHighlights();
      updateIdleCard();
      updateCommandCard();
    } else if (annotated) {
      updateIdleHighlights(); // a highlighted annotation's picks
    }
  }
  ScopedTiming actions("refresh actions");
  // The drag's first step is a change to undo, and takes the Redo steps.
  for (const char* id : {"edit.undo", "edit.redo"}) {
    if (const CommandDef* def = m_registry->find(QString::fromLatin1(id))) {
      m_registry->updateEnabled(*def, isAvailable(*def));
    }
  }
  updateWindowTitle();
#ifdef MITCAD_MACOS_NATIVE_UI
  if (m_nativeWindow) {
    refreshNativeWindow();
  }
#endif
  m_documentSession->notifyChanged();
  return true;
}

bool MainWindow::keepSelected(const SelectionItem& item) const {
  if (item.kind == SelectKind::Profile && m_sketch->draggingGeometry() && item.owner == m_sketch->uid()) {
    return true; // validate against the final regions when the drag ends
  }
  if (item.kind == SelectKind::SketchConstraint || item.kind == SelectKind::SketchDimension) {
    if (!m_sketch->isActive() || item.owner != m_sketch->uid()) {
      return false;
    }
    const sketch::SketchModel& model = m_sketch->model();
    if (item.kind == SelectKind::SketchDimension) {
      return model.dimension(item.name) != nullptr;
    }
    if (item.name.startsWith(QStringLiteral("fix:"))) {
      const QString entity = item.name.mid(4);
      const sketch::PointData* p = model.point(entity);
      const sketch::CurveData* c = model.curve(entity);
      return (p != nullptr && p->fixed) || (c != nullptr && c->fixed);
    }
    // A joint's Coincident symbol (mitcad#5551) while the curves still meet.
    if (const QString point = sketch::jointPoint(item.name); !point.isEmpty()) {
      return model.joint(point) != nullptr;
    }
    return model.constraint(item.name) != nullptr;
  }
  if (item.kind == SelectKind::Feature) {
    // A joint, as-built joint or constraint set while the model has it: its
    // highlight shows its sides (mitcad#523).
    if (!jointEntry(item.owner).isEmpty()) {
      return true;
    }
    // A construction curve (mitcad#3075): while its curve is drawn at the
    // marker; it makes no faces.
    if (const DocumentSnapshot::Feature* feature = m_snapshot.feature(item.owner);
        feature != nullptr && feature->makesCurve()) {
      return !itemShape(item).IsNull();
    }
    // A feature selected on the timeline (mitcad#28) while it has faces on
    // the bodies at the marker.
    if (TopExp_Explorer(itemShape(item), TopAbs_FACE).More()) {
      return true;
    }
    // A feature that changes no face but keeps lines of its inputs (Support
    // Regions' outlines of the areas it marks, mitcad#5173): selected for
    // them, which the view draws where they were (featureInputLines).
    return !featureInputLines(item).IsNull();
  }
  return !itemShape(item).IsNull();
}

std::vector<BodyDisplay> MainWindow::modelBodies() const { return displayBodies(nullptr); }

QByteArray MainWindow::embeddedImage(const QString& id, const QString& map) const {
  try {
    return QByteArray::fromBase64(queryObject({{QStringLiteral("query"), QStringLiteral("appearance_image")},
                                               {QStringLiteral("id"), id},
                                               {QStringLiteral("map"), map}})
                                      .value(QStringLiteral("data"))
                                      .toString()
                                      .toLatin1());
  } catch (const std::exception&) {
    return QByteArray();
  }
}

void MainWindow::resolveTextures(Appearance& appearance) const {
  if (!appearance.hasTexture) {
    return;
  }
  const QString id = appearance.id;
  // The base colour's image and every map's (mitcad#314).
  resolveTextureMaps(appearance.texture, documentFolder(),
                     [this, id](const QString& map) { return embeddedImage(id, map); });
}

std::vector<BodyDisplay> MainWindow::displayBodies(SectionTargets* unclipped) const {
  // Every visible body as its occurrences place it (components, F6), with
  // the occurrence, so that picks name the body's own faces and edges; in
  // its appearance's colour, and cut by a section analysis' plane or the
  // sketch's (Hide Above Sketch).
  const QJsonValue cut = cutPlane();
  // Each body's appearance (mitcad#46); an unknown id (an imported one)
  // shows the default look. Textures with the image files the renderer
  // and the shaded view read (mitcad#53, mitcad#2186), of the appearances
  // bodies and faces use (the library's woods and panels have textures
  // too, whose images are written out only once one is used).
  const QJsonArray bodiesListed = queryArray(QStringLiteral("bodies"));
  QSet<QString> used;
  for (const QJsonValue& value : bodiesListed) {
    const QJsonObject body = value.toObject();
    used.insert(shownBodyAppearance(body));
    for (const QJsonValue& face : body.value(QStringLiteral("face_appearances")).toArray()) {
      used.insert(face.toObject().value(QStringLiteral("appearance")).toString());
    }
  }
  // Only the appearances the bodies and faces use, none when they use
  // none (mitcad#4367): the whole list, the library's with their texture
  // sets, at every refresh was about a millisecond of each step of a
  // sketch drag, also in a design without bodies. Everything below reads
  // the appearances of `used` alone.
  QStringList usedIds;
  for (const QString& id : std::as_const(used)) {
    if (!id.isEmpty()) {
      usedIds << id;
    }
  }
  usedIds.sort();
  const QJsonArray appearancesListed =
      usedIds.isEmpty() ? QJsonArray()
                        : query({{QStringLiteral("query"), QStringLiteral("appearances")},
                                 {QStringLiteral("ids"), QJsonArray::fromStringList(usedIds)}})
                              .toArray();
  m_appearancesRead = static_cast<int>(appearancesListed.size());
  QHash<QString, Appearance> known = appearancesById(appearancesOf(appearancesListed));
  // A library look set since the last refresh, on a body or a face, by
  // hand, by its material or by its component (the `bodies` query's
  // appearance is the one it shows), gets its texture set (mitcad#4092):
  // not for a section round's targets.
  if (unclipped == nullptr) {
    noteLibraryLooks(appearancesListed, used);
  }
  for (Appearance& appearance : known) {
    // Not for a section round's targets (mitcad#3408): it reads only the
    // bodies' shapes and placements, at every step of a drag.
    if (unclipped == nullptr && appearance.hasTexture && used.contains(appearance.id)) {
      resolveTextures(appearance);
    }
  }
  QHash<QString, Appearance> looks;
  // Faces with appearances of their own (mitcad#53): the names they find
  // at the marker, by appearance.
  QHash<QString, QVector<QPair<QStringList, QString>>> faceAppearances;
  // The way a Build panel's own grain runs (mitcad#2604), by body.
  QHash<QString, std::array<double, 3>> grains;
  for (const QJsonValue& value : bodiesListed) {
    const QJsonObject body = value.toObject();
    const QString uid = body.value(QStringLiteral("uid")).toString();
    const auto appearance = known.constFind(shownBodyAppearance(body));
    if (appearance != known.cend()) {
      looks.insert(uid, appearance.value());
    }
    if (const std::optional<std::array<double, 3>> grain = bodyGrainOf(body)) {
      grains.insert(uid, *grain);
    }
    for (const QJsonValue& face : body.value(QStringLiteral("face_appearances")).toArray()) {
      QStringList names;
      for (const QJsonValue& name : face.toObject().value(QStringLiteral("faces")).toArray()) {
        names << name.toString();
      }
      faceAppearances[uid].append({names, face.toObject().value(QStringLiteral("appearance")).toString()});
    }
  }
  // The faces of a shown shape by their names, grouped by appearance (a
  // face named twice takes the later one).
  const auto faceLooksOf = [&](const QString& uid, const geometry::Shape& shape) {
    std::vector<BodyDisplay::FaceLook> faceLooks;
    std::map<int, QString> byFace;
    for (const auto& [names, id] : faceAppearances.value(uid)) {
      for (const QString& name : names) {
        for (const int face : shape.find_faces(utf8(name))) {
          byFace[face] = id;
        }
      }
    }
    std::map<QString, std::vector<int>> byAppearance;
    for (const auto& [face, id] : byFace) {
      byAppearance[id].push_back(face);
    }
    for (const auto& [id, faces] : byAppearance) {
      BodyDisplay::FaceLook look;
      look.faces = faces;
      // An unknown id: the default look.
      if (const auto appearance = known.constFind(id); appearance != known.cend()) {
        look.appearance = appearance.value();
        look.color = appearance->displayColor;
      }
      faceLooks.push_back(std::move(look));
    }
    return faceLooks;
  };
  // Sheets shown flat (mitcad#210): their valid Flat Pattern's developed
  // solid in place of the folded body, in the body's coordinates.
  QSet<QString> flat;
  try {
    for (const QJsonValue& value : queryArray(QStringLiteral("sheet_bodies"))) {
      const QJsonObject pattern = value.toObject().value(QStringLiteral("flat_pattern")).toObject();
      if (pattern.value(QStringLiteral("shown")).toBool() &&
          pattern.value(QStringLiteral("status")).toString() == QStringLiteral("valid")) {
        flat.insert(value.toObject().value(QStringLiteral("body")).toString());
      }
    }
  } catch (const std::exception&) {
  }
  std::vector<BodyDisplay> bodies;
  // The bodies the plane cuts, by index into `bodies`, with their targets.
  SectionTargets cutting;
  cutting.plane = cut;
  // While a 2D sketch is edited (mitcad#3236): its Hide Bodies leaves out
  // every body it would show (the one under its plane, the occurrences', a
  // flat pattern shown in place of its body), and with them their caps and
  // picks; its Fade Bodies draws them as see-through as Preferences ›
  // Sketch says. The light bulbs, isolation and transparency stay as they
  // are, and show again with the sketch's usual look.
  using BodyLook = sketch::SketchController::BodyLook;
  const BodyLook look = sketchShown() ? m_sketch->bodyLook() : BodyLook::Usual;
  const double fade = look == BodyLook::Faded ? sketch::fadeBodiesPercent() / 100.0 : 0.0;
  // Under a 2D or 3D sketch being edited the bodies' edges keep their
  // default look, lighter than the sketch's lines, whatever Preferences ›
  // Display › Body edge color and width say for modeling (mitcad#3839);
  // leaving the sketch draws them in the chosen look again.
  const bool sketchBackdrop = sketchShown() || (m_sketch3d != nullptr && m_sketch3d->isActive());
  // The hidden bodies too while Show Surrounding Bodies shows some
  // (mitcad#3114): those a toggle that is on shows are drawn, the design's
  // light bulbs and isolation as they are.
  const QJsonArray placed =
      look == BodyLook::Hidden ? QJsonArray()
      : m_surrounding.isEmpty()
          ? queryArray(QStringLiteral("instances"))
          : query({{QStringLiteral("query"), QStringLiteral("instances")}, {QStringLiteral("hidden"), true}}).toArray();
  // Component Colors' grouping (mitcad#5523, View › Component Colors): each
  // body's palette index by its component, occurrence or top-level item.
  const ComponentColorGroups colorGroups(
      m_snapshot.components, m_snapshot.occurrences,
      m_viewController != nullptr ? m_viewController->settings().componentColorGrouping
                                  : ComponentColorGrouping::Component);
  // Each body's shape and flat pattern once, however often it is placed
  // (mitcad#7018).
  QHash<QString, std::shared_ptr<geometry::Shape>> shapes;
  QHash<QString, std::shared_ptr<geometry::Shape>> developedShapes;
  for (const QJsonValue& value : placed) {
    const QJsonObject instance = value.toObject();
    const QString uid = instance.value(QStringLiteral("body")).toString();
    const QString occurrence = pathOf(instance.value(QStringLiteral("path")));
    const bool surrounding = !m_surrounding.isEmpty() && m_surrounding.isShown(uid, occurrence);
    if (!surrounding && (!instance.value(QStringLiteral("visible")).toBool(true) || !isIsolated(uid, occurrence))) {
      continue;
    }
    // Drawn elsewhere by a command's preview (mitcad#4533: Mount
    // Component's component where it goes).
    if (std::any_of(m_occurrencesHidden.cbegin(), m_occurrencesHidden.cend(), [&occurrence](const QString& hidden) {
          return occurrence == hidden || occurrence.startsWith(hidden + QLatin1Char('/'));
        })) {
      continue;
    }
    // Left out while Edit Form's Display is Box (mitcad#5525): the cage's
    // faces stand for it.
    if (!m_formBodiesLeftOut.isEmpty() && uid.startsWith(m_formBodiesLeftOut + QLatin1Char('.'))) {
      continue;
    }
    if (!shapes.contains(uid)) {
      shapes.insert(uid, idleDocument().body_shape(utf8(uid)));
    }
    std::shared_ptr<geometry::Shape> shape = shapes.value(uid);
    if (!shape) {
      continue;
    }
    // A flat pattern is never cut: a section round's targets (mitcad#3408)
    // need not develop it.
    bool shownFlat = false;
    if (flat.contains(uid) && unclipped == nullptr) {
      if (!developedShapes.contains(uid)) {
        std::shared_ptr<geometry::Shape> developed;
        try {
          developed = idleDocument().analysis_shape(rustStr(
              compactJson({{QStringLiteral("shape"), QStringLiteral("flat_pattern")}, {QStringLiteral("body"), uid}})));
        } catch (const std::exception&) {
          // No valid pattern now: the folded body.
        }
        developedShapes.insert(uid, developed);
      }
      if (const std::shared_ptr<geometry::Shape> developed = developedShapes.value(uid)) {
        shape = developed;
        shownFlat = true;
      }
    }
    const QJsonArray rows = instance.value(QStringLiteral("transform")).toArray();
    if (!cut.isNull() && !flat.contains(uid)) {
      // The cut is in design coordinates. Clip in this occurrence's local
      // coordinates, then retain its normal display placement.
      cutting.which.push_back(bodies.size());
      cutting.targets.append(QJsonObject{{QStringLiteral("body"), uid}, {QStringLiteral("occurrence"), occurrence}});
      cutting.keys << sectionClipKey(uid, occurrence, rows);
    }
    BodyDisplay display;
    display.uid = utf8(uid);
    // A machined occurrence's piece (mitcad#2131) is drawn as the body it
    // stands for: its component and its look.
    const QString source = instance.value(QStringLiteral("machined_from")).toString(uid);
    display.component = utf8(m_snapshot.bodies.value(source).component);
    display.componentColor = colorGroups.index(m_snapshot.bodies.value(source).component, occurrence);
    display.shape = shape;
    display.flat = shownFlat;
    if (const auto bodyLook = looks.constFind(source); bodyLook != looks.cend()) {
      display.color = bodyLook->displayColor;
      display.appearance = bodyLook.value();
    }
    if (const auto grain = grains.constFind(source); grain != grains.cend()) {
      display.grain = grain.value();
    }
    if (!isIdentity(rows)) {
      display.placement = TopLoc_Location(trsfOf(rows));
    }
    display.occurrence = utf8(occurrence);
    // The body's or an occurrence's on its path (mitcad#1093), or a group's
    // Set All to Transparent that covers it here, for the view alone
    // (mitcad#3286): the body's own setting stays as it is under it.
    display.transparent = instance.value(QStringLiteral("transparent")).toBool() ||
                          (!m_seeThrough.isEmpty() && m_seeThrough.covers(source, occurrence));
    // Cycle Bodies' step (mitcad#3251): the focused placement or the others
    // see-through while the cycle runs, for the view alone.
    if (m_bodyCycle.changesLooks()) {
      display.transparent = m_bodyCycle.seeThrough(uid, occurrence, display.transparent);
    }
    display.fade = fade; // the sketch's Fade Bodies (mitcad#3236)
    display.sketchBackdrop = sketchBackdrop; // mitcad#3839
    bodies.push_back(display);
  }
  if (unclipped != nullptr) {
    *unclipped = std::move(cutting);
    return bodies;
  }
  if (!cutting.which.empty()) {
    useClips(cutting, bodies);
  } else {
    // No body to cut, or no section (mitcad#1230): nothing failed, and no
    // clip is missing (mitcad#3086).
    m_sectionState.pending = false;
    m_sectionState.outcome = SectionOutcome{};
    m_sectionState.outcome.plane = cut;
    if (cut.isNull() && !m_sectionState.clips.isEmpty()) {
      // Whole again: what was kept goes, with the copies of the bodies the
      // section's rounds read (mitcad#4530): on a large assembly a copy of
      // every body a plane had reached, with its meshes, stayed with the
      // body after the section was hidden or its panel closed.
      for (const SectionClip& clip : std::as_const(m_sectionState.clips)) {
        if (clip.source) {
          clip.source->drop_section_copy();
        }
      }
      m_sectionState.clips.clear();
      m_sectionState.plane = QJsonValue();
      m_sectionState.fromRounds = false;
    }
  }
  // The faces shown in appearances of their own, by body and appearance
  // (a feature's faces too, mitcad#5754), logged when they change for UI
  // tests: `View face looks: F1.b0 paint_red 10`, with ` textured` where
  // the view draws a texture on them (faceLookLog, mitcad#5876).
  QStringList shownLooks;
  for (BodyDisplay& body : bodies) {
    const QString uid = QString::fromStdString(body.uid);
    if (faceAppearances.contains(uid)) {
      body.faceLooks = faceLooksOf(uid, *body.shape);
      for (const BodyDisplay::FaceLook& faceLook : body.faceLooks) {
        shownLooks << faceLookLog(body.uid, faceLook);
      }
    }
  }
  if (unclipped == nullptr) {
    const QString logged = shownLooks.isEmpty() ? QStringLiteral("none") : shownLooks.join(QStringLiteral(", "));
    if (logged != m_loggedFaceLooks) {
      m_loggedFaceLooks = logged;
      qDebug().noquote() << QStringLiteral("View face looks: %1").arg(logged);
    }
  }
  return bodies;
}

void MainWindow::useClips(const SectionTargets& cut, std::vector<BodyDisplay>& bodies) const {
  SectionState& kept = m_sectionState;
  // Section Analysis' plane, clipped by the section worker's rounds
  // (mitcad#3086): never here. Its kept clips stay until a round at the
  // new plane lands (showSectionRound), and show what they have meanwhile.
  const bool byRounds = m_sectionWorker != nullptr && !m_section.isNull() && cut.plane == m_section;
  if (kept.plane != cut.plane && !byRounds) {
    kept.clips.clear();
    kept.plane = cut.plane;
    kept.fromRounds = false;
  }
  const bool samePlane = kept.plane == cut.plane;
  // Hide Above Sketch's clips are not shown at Section Analysis' plane.
  // Nor a round's under a stand-in for a plane that keeps more (mitcad#8164).
  const bool showKept = samePlane || (kept.fromRounds && !kept.standInWhole);
  kept.pending = false;
  // Those clipped at this plane before (a round's, an earlier call's),
  // while their shapes and placements are the same.
  std::vector<std::size_t> missing; // into cut's lists
  std::vector<std::size_t> which;   // into bodies
  QJsonArray targets;
  for (std::size_t i = 0; i < cut.which.size(); ++i) {
    BodyDisplay& body = bodies[cut.which[i]];
    const auto found = kept.clips.constFind(cut.keys.value(static_cast<qsizetype>(i)));
    if (found != kept.clips.cend() && found->source == body.shape && showKept) {
      if (found->shape) {
        body.sectioned = !found->shape->occt().IsSame(body.shape->occt());
        body.uncut = body.sectioned ? body.shape : nullptr; // for its caps (mitcad#943)
        body.shape = found->shape;
        body.caps = body.sectioned ? found->caps : nullptr; // worked out with the clip (mitcad#3086)
      }
      if (samePlane) {
        continue;
      }
    }
    if (byRounds) {
      // Shown as the kept clips have it, or whole, until its round lands.
      kept.pending = true;
      continue;
    }
    missing.push_back(i);
    which.push_back(cut.which[i]);
    targets.append(cut.targets.at(static_cast<qsizetype>(i)));
  }
  if (kept.pending) {
    // The round that brings them, once whoever shows these bodies is done
    // (catchUpSection). What the plane did is told once it has landed: the
    // warning and the analysis' row stay as they were meanwhile.
    if (!kept.scheduled) {
      kept.scheduled = true;
      MainWindow* window = const_cast<MainWindow*>(this);
      QTimer::singleShot(0, window, [window] {
        window->m_sectionState.scheduled = false;
        window->catchUpSection();
      });
    }
    return;
  }
  if (!missing.empty()) {
    // Clipped here, and their new shapes meshed, beside a round that may
    // run: the section worker reads only what was detached from the bodies
    // (mitcad#438).
    QStringList errors;
    const std::vector<std::shared_ptr<geometry::Shape>> left =
        clipBodies(idleDocument(), cut.plane, targets, which, bodies, errors);
    for (std::size_t k = 0; k < missing.size(); ++k) {
      BodyDisplay& body = bodies[which[k]];
      const std::shared_ptr<geometry::Shape> shape = k < left.size() ? left[k] : nullptr;
      kept.clips.insert(cut.keys.value(static_cast<qsizetype>(missing[k])),
                        SectionClip{body.shape, shape, errors.value(static_cast<qsizetype>(k)), nullptr});
      if (shape) {
        // Cut, not left whole: drawn behind its caps (mitcad#784).
        body.sectioned = !shape->occt().IsSame(body.shape->occt());
        body.uncut = body.sectioned ? body.shape : nullptr; // for its caps (mitcad#943)
        body.shape = shape;
      }
    }
  }
  // What the plane did to each body (mitcad#1230), for the warning of the
  // failed clips and the analysis' row: a failed clip shows the body
  // whole; a clip that is the body itself keeps it whole, one without
  // faces removes it, any other cuts it (a sliver too).
  SectionOutcome outcome;
  outcome.plane = cut.plane;
  for (std::size_t i = 0; i < cut.which.size(); ++i) {
    const BodyDisplay& body = bodies[cut.which[i]];
    const auto found = kept.clips.constFind(cut.keys.value(static_cast<qsizetype>(i)));
    if (found == kept.clips.cend()) {
      continue;
    }
    if (!found->shape) {
      if (!outcome.failed.contains(QString::fromStdString(body.uid))) {
        outcome.failed << QString::fromStdString(body.uid);
        outcome.errors << found->error;
      }
    } else if (found->source && found->shape->occt().IsSame(found->source->occt())) {
      ++outcome.kept;
    } else if (!TopExp_Explorer(found->shape->occt(), TopAbs_FACE).More()) {
      ++outcome.removed;
    } else {
      ++outcome.cut;
    }
  }
  kept.outcome = outcome;
}

QString MainWindow::documentFolder() const {
  const QString file = editedDesignFile();
  return file.isEmpty() ? QString() : QFileInfo(file).absolutePath();
}

Selection MainWindow::appearanceTargets() const {
  // Faces get appearances of their own (mitcad#53); bodies, edges and
  // vertices stand for their bodies.
  Selection targets;
  for (const SelectionItem& item : m_selection) {
    const bool onBody = item.kind == SelectKind::Body || item.kind == SelectKind::Face ||
                        item.kind == SelectKind::Edge || item.kind == SelectKind::Vertex;
    if (!onBody || item.owner.isEmpty()) {
      continue;
    }
    SelectionItem target = item;
    if (item.kind != SelectKind::Face) {
      target = SelectionItem{SelectKind::Body, item.owner, QString(), QString()};
    }
    target.occurrence.clear();
    target.at.reset();
    if (!targets.contains(target)) {
      targets << target;
    }
  }
  return targets;
}

bool MainWindow::isIsolated(const QString& body, const QString& occurrence) const {
  if (m_isolation.isEmpty()) {
    return true;
  }
  return std::any_of(m_isolation.begin(), m_isolation.end(), [&](const SelectionItem& item) {
    if (item.kind == SelectKind::Body) {
      return item.owner == body && item.occurrence == occurrence;
    }
    return item.kind == SelectKind::Component &&
           (occurrence == item.occurrence || occurrence.startsWith(item.occurrence + QLatin1Char('/')));
  });
}

void MainWindow::readPlacements() {
  m_placements.clear();
  std::function<void(const QVector<DocumentSnapshot::Occurrence>&)> place =
      [this, &place](const QVector<DocumentSnapshot::Occurrence>& occurrences) {
        for (const DocumentSnapshot::Occurrence& occurrence : occurrences) {
          m_placements.insert(occurrence.path, trsfOf(occurrence.world));
          place(occurrence.children);
        }
      };
  place(m_snapshot.occurrences);
}

TopLoc_Location MainWindow::placementOf(const QString& occurrence) const {
  // Where an inspection shows it at a position of a motion (mitcad#7238).
  if (const auto posed = m_motionPose.constFind(occurrence); posed != m_motionPose.cend()) {
    return TopLoc_Location(posed.value());
  }
  const auto placement = m_placements.constFind(occurrence);
  return placement == m_placements.cend() ? TopLoc_Location() : TopLoc_Location(placement.value());
}

void MainWindow::showBodies() {
  // Its two largest parts for an open's line (mitcad#4664).
  QElapsedTimer part;
  part.start();
  ScopedTiming instances("bodies instances");
  std::vector<BodyDisplay> bodies = modelBodies();
  if (m_gravity != nullptr) {
    m_gravity->placeShown(bodies); // a hanging item's body faded (mitcad#1713)
  }
  // At the shown explode view's places, with its trail lines (mitcad#2113).
  explodeBodies(bodies);
  // The sheet the Folding panel shows, at its stage (mitcad#6759).
  foldBodies(bodies);
  // What it read (mitcad#4367): the appearances of the bodies shown only.
  if (timingLogged()) {
    instances.setDetail(QStringLiteral("%1 bodies, %2 appearances read").arg(static_cast<qulonglong>(bodies.size())).arg(m_appearancesRead));
  }
  instances.finish();
  BusyTurns::turnIfDue(); // an open's (mitcad#5372)
  m_refreshTimes.bodiesListed = part.restart();
  // The parts nested on the visible nest setups' sheets (mitcad#3698),
  // pickable as their sources; the rest below is the design's own bodies'.
  std::vector<BodyDisplay> withCopies = bodies;
  appendNestCopies(withCopies);
  if (!m_motionPose.isEmpty()) {
    // At the position of a motion an inspection shows (mitcad#7238); the
    // view goes back to the bodies as they are now.
    m_motionPoseBase = withCopies;
    placeAtPose(withCopies);
  }
  m_viewer->setBodies(withCopies);
  m_refreshTimes.bodiesDrawn = part.elapsed();
  if (!cutPlane().isNull()) {
    sectionHatchSpacingOf(bodies); // the section's one hatch spacing (mitcad#5023)
  }
  showSectionCaps(bodies);
  showSectionStandIn(); // while the section's cut is late (mitcad#8164)
  // Bodies the section shows whole because their clip failed, or a plane
  // that cuts none (mitcad#1230); once the clips missing are in
  // (mitcad#3086).
  if (!m_sectionState.pending) {
    reportSectionClips();
  }
  // The panel's measurement once the view has the section's bodies
  // (mitcad#438).
  measureIfWaiting();
  ScopedTiming reach("bodies sketch reach");
  logSketchReach(bodies);
  reach.finish();
  ScopedTiming threads("bodies threads");
  showThreads(bodies);
  threads.finish();
  // The punched forms on sheets shown flat (mitcad#3265).
  showFlatForms(bodies);
  // The design printer's build volume, when shown (mitcad#640).
  if (m_viewController != nullptr && m_viewController->buildVolumeShown()) {
    m_viewController->refreshBuildVolume();
  }
  // What is shown, and the middle of each body for UI tests to click on
  // (logged by logBodyPlaces as the view moves).
  QStringList shown;
  m_bodyCenters.clear();
  ++m_bodyCentersChanges;
  QHash<const void*, gp_Pnt> centers; // of the shapes, kept for the next time
  for (const BodyDisplay& body : withCopies) {
    const QString uid = QString::fromStdString(body.uid);
    const QString occurrence = QString::fromStdString(body.occurrence);
    QString label = occurrence.isEmpty() ? uid : QStringLiteral("%1 in %2").arg(uid, occurrence);
    // A nested copy (mitcad#3698): "F1.b0 nested 1/S01-2".
    if (!body.nestCopy.empty()) {
      label += QStringLiteral(" nested %1").arg(QString::fromStdString(body.nestCopy));
    }
    shown << label;
    const TopoDS_Shape& shape = body.shape->occt();
    // Keyed by the shape's data without its location: a moved body shares
    // it with the body before the move, as a location (mitcad#838).
    const void* key = shape.TShape().get();
    if (!m_localCenters.contains(key)) {
      Bnd_Box box;
      BRepBndLib::Add(shape.Located(TopLoc_Location()), box);
      if (box.IsVoid()) {
        continue;
      }
      m_localCenters.insert(key, gp_Pnt((box.CornerMin().XYZ() + box.CornerMax().XYZ()) / 2.0));
    }
    const gp_Pnt center = m_localCenters.value(key);
    centers.insert(key, center);
    m_bodyCenters.append(
        {label, center.Transformed(body.placement.Transformation() * shape.Location().Transformation())});
  }
  m_localCenters = centers;
  const QString logged = shown.join(QStringLiteral(", "));
  if (logged != m_loggedBodies) {
    m_loggedBodies = logged;
    qDebug().noquote() << QStringLiteral("Bodies shown: %1")
                              .arg(logged.isEmpty() ? QStringLiteral("none") : logged);
  }
  logBodyPlaces();
}

void MainWindow::logBodyPlaces() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (!m_viewer->isVisible()) {
    return;
  }
  // Not at each frame of a navigation, but where it ended
  // (navigationFinished), as the sketch's places (mitcad#2997): while an
  // orbit of a design of many bodies moved them all, each frame wrote a
  // line for every body, to the log and the terminal or the system's log.
  if (m_viewer->isNavigating()) {
    return;
  }
  // Nor again after a frame that moved neither the bodies, the camera nor
  // the view (a frame for a sketch tool's preview, a hover's highlight).
  const auto placesFor = std::make_tuple(m_bodyCentersChanges, m_viewer->cameraChanges(),
                                         m_viewer->mapTo(window(), QPoint(0, 0)), m_viewer->size());
  if (m_bodyPlacesFor == placesFor) {
    return;
  }
  m_bodyPlacesFor = placesFor;
  QStringList places;
  for (const auto& [label, center] : std::as_const(m_bodyCenters)) {
    const QPoint at = m_viewer->mapTo(window(), m_viewer->toWidget(center));
    places << QStringLiteral("Body %1 at %2,%3").arg(label).arg(at.x()).arg(at.y());
  }
  const QString logged = places.join(QLatin1Char('\n'));
  if (logged != m_loggedBodyPlaces) {
    m_loggedBodyPlaces = logged;
    for (const QString& line : std::as_const(places)) {
      qDebug().noquote() << line;
    }
  }
}

// A sketch's profiles are hidden once they have been extruded; the
// sketch being edited shows all of them (unless the palette says not to),
// and so do one the user showed and one a command shows for its time
// (mitcad#546: an edited feature's). Hidden sketches show none.
void MainWindow::showProfiles() {
  // Region hashes and faces change at every drag step. Keep the curves
  // live, and read/build the final profiles once the drag ends. A drawing
  // sketch has none, and its drag's step changes none (mitcad#6875).
  if (m_sketch->draggingGeometry() || sheetSketchDragStep()) {
    return;
  }
  const QString active = m_sketch->isActive() ? m_sketch->uid() : QString();
  std::vector<std::pair<ProfileKey, TopoDS_Shape>> profiles;
  // The regions outside their sketch's outline set (a hole's disc), drawn
  // without fill (mitcad#2194).
  std::set<ProfileKey> unfilled;
  std::map<std::string, QString> occurrences; // of sketches of placed components
  QHash<QString, ProfileFace> faces;
  // The curved face of each sketch on one (mitcad#1768), read once here;
  // none for a plane. From the `sketch` query a refresh reads anyway
  // (m_sketchQueries), else from the `sketch_surface` query, which answers
  // the face alone (mitcad#5397: the `sketch` query of a dense drawing's
  // sketch took 0.5 s at an edit's start, for its `surface` only).
  QHash<QString, std::optional<mitcad::sketch::SketchSurface>> surfaces;
  const auto surfaceOf = [this, &surfaces](const QString& uid) {
    const auto known = surfaces.constFind(uid);
    if (known != surfaces.cend()) {
      return *known;
    }
    std::optional<mitcad::sketch::SketchSurface> found;
    try {
      const bool read = m_sketchQueries && m_sketchQueries->contains(uid);
      const QJsonObject answer =
          read ? query({{QStringLiteral("query"), QStringLiteral("sketch")}, {QStringLiteral("uid"), uid}}).toObject()
               : query({{QStringLiteral("query"), QStringLiteral("sketch_surface")}, {QStringLiteral("sketch"), uid}})
                     .toObject();
      found = mitcad::sketch::SketchSurface::fromJson(answer.value(QStringLiteral("surface")));
    } catch (const std::exception&) {
      // A sketch that was just taken back: drawn flat, as before.
    }
    surfaces.insert(uid, found);
    return found;
  };
  ScopedTiming asked("profiles query");
  const QJsonArray all =
      query({{QStringLiteral("query"), QStringLiteral("profiles")}, {QStringLiteral("hashes"), true}}).toArray();
  asked.setDetail(QStringLiteral("%1 profiles").arg(all.size()));
  asked.finish();
  m_currentProfiles = all;
  // The 3D sketches' closed flat loops out of their sketch planes, while an
  // input takes them (followSpatialLoops, mitcad#7383): drawn and picked as
  // the regions are, and no region to anything else.
  QJsonArray listed = all;
  std::set<ProfileKey> inOwnPlanes;
  if (m_spatialLoops && hasSpatialSketch()) {
    const QJsonArray loops = query({{QStringLiteral("query"), QStringLiteral("spatial_profiles")}}).toArray();
    for (const QJsonValue& loop : loops) {
      listed.append(loop);
      inOwnPlanes.insert(ProfileKey{utf8(loop.toObject().value(QStringLiteral("sketch")).toString()),
                                    utf8(loop.toObject().value(QStringLiteral("region")).toString())});
    }
    qDebug().noquote() << QStringLiteral("Profiles out of their sketch planes: %1").arg(loops.size());
  }
  m_viewer->setProfilesInOwnPlanes(std::move(inOwnPlanes));
  // The faces built and kept, apart from the view's display of them
  // (mitcad#4966: a refresh of a dense drawing's profiles took 22 s, its
  // display 1.5 s).
  ScopedTiming built("profile faces");
  int facesBuilt = 0;
  int facesKept = 0;
  int facesFromRoll = 0; // built in the roll's job (mitcad#5714)
  // Each profile shown, in the order of the list: its face kept, or built
  // below (mitcad#5257: a dense drawing's 203 faces, one of them a frame
  // round 202 rings, took 2.7 s one after another on the window's thread).
  struct Shown {
    QString sketch;
    std::string region;
    QString key;
    QString hash;
    QString occurrence;
    gp_Trsf placement;
    std::optional<mitcad::sketch::SketchSurface> surface;
    bool unfilled = false;
    TopoDS_Shape face; // kept
    TopoDS_Shape flat; // else built in the roll's job, not laid or placed yet
    int prepared = -1; // else its index in `prepared`
    TopoDS_Shape unplaced{}; // kept: the face before its occurrence placed it
  };
  std::vector<Shown> shownProfiles;
  std::vector<rust::Box<PreparedProfile>> prepared;
  for (const QJsonValue& value : std::as_const(listed)) {
    const QJsonObject profile = value.toObject();
    const QString sketch = profile.value(QStringLiteral("sketch")).toString();
    if (sketch == active) {
      if (!m_sketch->showProfiles()) {
        continue;
      }
    } else {
      const DocumentSnapshot::Feature* feature = m_snapshot.feature(sketch);
      const bool shownByUser = (feature != nullptr && feature->visibleSet && feature->visible) ||
                               m_commandSketches.used().contains(sketch);
      if (!sketchShown(sketch) || (!shownByUser && profile.value(QStringLiteral("consumed")).toBool())) {
        continue;
      }
    }
    const std::string region = utf8(profile.value(QStringLiteral("region")).toString());
    const QString occurrence = placingOccurrence(sketch);
    if (!occurrence.isEmpty()) {
      if (sketch != active && !sketchDrawnAt(occurrence)) {
        // The component's occurrence is hidden, or isolated out
        // (mitcad#4455; not the edited sketch's, mitcad#1194).
        continue;
      }
      occurrences[utf8(sketch)] = occurrence;
    }
    // A face built before is used again while the region's geometry and
    // place (the model's hash) and its occurrence's placement stay, so the
    // view keeps its display of it. The faces are the view's own: built
    // here, or in the roll's job for this refresh alone (mitcad#5714), from
    // the region's numbers and handed to nothing but the view, which meshes
    // them on this thread (mitcad#1586, OcctViewer::setProfiles); never pass
    // one to the model or a job.
    const QString key = sketch + QLatin1Char('|') + QString::fromStdString(region);
    // A sketch on a cylindrical or conical face (mitcad#1768): its regions
    // laid onto the face, kept while the face stays as well.
    const std::optional<mitcad::sketch::SketchSurface> surface = surfaceOf(sketch);
    QString hash = profile.value(QStringLiteral("hash")).toString();
    const QString flatHash = hash; // of the region alone
    if (surface && !hash.isEmpty()) {
      hash += QStringLiteral("|") + surface->signature();
    }
    const gp_Trsf placement = placementOf(occurrence).Transformation();
    auto cached = m_profileFaces.constFind(key);
    bool known = cached != m_profileFaces.cend();
    if (!known) {
      cached = m_profileFacesAside.constFind(key);
      known = cached != m_profileFacesAside.cend();
    }
    Shown entry{sketch, region, key, hash, occurrence, placement, surface, mitcad::cmd::unfilledProfile(profile),
                TopoDS_Shape(), TopoDS_Shape(), -1};
    if (known && !hash.isEmpty() && cached->hash == hash &&
        sameTransformation(cached->placement, placement)) {
      entry.face = cached->face;
      entry.unplaced = cached->unplaced;
      ++facesKept;
    } else if (TopoDS_Shape flat = takeRollFace(key, flatHash); !flat.IsNull()) {
      entry.flat = flat;
      ++facesFromRoll;
    } else {
      // Its numbers copied from the document now, its face built below.
      entry.prepared = static_cast<int>(prepared.size());
      prepared.push_back(idleDocument().prepare_profile(utf8(sketch), region));
      ++facesBuilt;
    }
    shownProfiles.push_back(std::move(entry));
  }
  // The faces neither kept nor built in the roll's job, built on all cores
  // (mitcad#5257), each from its own copy of the region's numbers
  // (PreparedProfile, which reads no document): new shapes that nothing
  // else holds until the loop below takes them, here on the window's
  // thread, as before.
  const std::vector<TopoDS_Shape> builtFaces = buildProfileFaces(prepared);
  for (Shown& entry : shownProfiles) {
    TopoDS_Shape face = entry.face;
    if (entry.prepared >= 0 || !entry.flat.IsNull()) {
      // Null when OCCT cannot build it, e.g. 1e-9 mm from a hand-edited file.
      face = entry.flat.IsNull() ? builtFaces[static_cast<std::size_t>(entry.prepared)] : entry.flat;
      if (face.IsNull()) {
        qWarning().noquote() << "Profile not shown:" << QString::fromStdString(entry.region);
        continue;
      }
      if (entry.surface) {
        // Flat in the face's carrier plane, laid onto the face (mitcad#1768).
        const TopoDS_Shape onFace = mitcad::sketch::wrappedFace(face, *entry.surface);
        if (onFace.IsNull()) {
          qWarning().noquote() << "Profile not laid onto its face:" << QString::fromStdString(entry.region);
          continue;
        }
        face = onFace;
        qDebug().noquote() << QStringLiteral("Profile %1 of %2 laid onto its face")
                                  .arg(QString::fromStdString(entry.region), entry.sketch);
      }
      entry.unplaced = face;
      if (!entry.occurrence.isEmpty()) {
        face = face.Moved(TopLoc_Location(entry.placement));
      }
    }
    faces.insert(entry.key, {entry.hash, entry.placement, face, entry.unplaced});
    profiles.emplace_back(ProfileKey{utf8(entry.sketch), entry.region}, face);
    if (entry.unfilled) {
      unfilled.insert(ProfileKey{utf8(entry.sketch), entry.region});
    }
  }
  built.setDetail(QStringLiteral("%1 built, %2 kept, %3 from the roll's job")
                      .arg(facesBuilt)
                      .arg(facesKept)
                      .arg(facesFromRoll));
  built.finish();
  // A dense sketch's faces, all of them hidden now, wait for its next edit
  // (mitcad#6402), as the view's regions do (OcctViewer::setProfilesAside).
  if (!faces.isEmpty()) {
    m_profileFacesAside.clear();
  } else if (static_cast<std::size_t>(m_profileFaces.size()) >= denseLeast(kDenseRegions)) {
    m_profileFacesAside = m_profileFaces;
  }
  m_profileFaces = faces;
  m_viewer->setProfilesAwaited(m_mode == Mode::Command && m_session == nullptr);
  m_viewer->setProfiles(profiles, occurrences, unfilled);
}

bool MainWindow::hasSpatialSketch() const {
  return std::any_of(m_snapshot.features.cbegin(), m_snapshot.features.cend(),
                     [](const DocumentSnapshot::Feature& feature) { return feature.isSpatialSketch(); });
}

void MainWindow::followSpatialLoops(bool takes) {
  if (takes == m_spatialLoops) {
    return;
  }
  m_spatialLoops = takes;
  if (!hasSpatialSketch()) {
    return;
  }
  if (!modelBusy()) {
    showProfiles();
    return;
  }
  // Another input clicked while a preview computes: once the model is back.
  whenIdle(this, [this] {
    showProfiles();
    logPickPlaces(m_pickPlacesFilter);
  });
}

void MainWindow::refreshAutoselect() {
  if (m_sketch->draggingGeometry() || sheetSketchDragStep()) {
    return;
  }
  ScopedTiming timing("autoselect profiles"); // (mitcad#4966)
  const QJsonObject answer = queryObject({{QStringLiteral("query"), QStringLiteral("autoselect_profiles")}});
  const QString sketch = answer.value(QStringLiteral("sketch")).toString();
  m_autoselect->setProfiles(AutoselectProfiles::read(answer, placingOccurrence(sketch)));
}

QString MainWindow::placingOccurrence(const QString& feature) const {
  if (!feature.isEmpty() && feature == editingSketchUid()) {
    return m_sketchOccurrence; // where sketch mode shows it (mitcad#505), either kind
  }
  const DocumentSnapshot::Feature* entry = m_snapshot.feature(feature);
  if (entry == nullptr) {
    return QString();
  }
  if (entry->isAnySketch()) {
    // A finished sketch where it was made, never where Isolate hides it
    // (mitcad#4455): a component placed several times has it drawn, picked
    // and its profiles taken at one occurrence.
    return sketch_place::drawnAt(m_snapshot, m_isolation, entry->component, sketchMadeAt(feature));
  }
  return m_snapshot.firstOccurrence(entry->component);
}

QStringList MainWindow::sketchMadeAt(const QString& uid) const {
  // Its plane's and projections' links (the timeline's geometry_links):
  // their target is where its component was seen as it was made; then the
  // place Finish Sketch saved with the design (mitcad#4478), which a
  // design opened again still has.
  const DocumentSnapshot::Feature* entry = m_snapshot.feature(uid);
  return entry != nullptr ? sketch_place::madeAt(*entry) : QStringList();
}

void MainWindow::keepSketchPlace(const QString& uid) {
  if (m_sketchOccurrence.isEmpty()) {
    return; // the root's sketch: no occurrence
  }
  const DocumentSnapshot::Feature* entry = m_snapshot.feature(uid);
  if (entry == nullptr && refreshSnapshot()) {
    entry = m_snapshot.feature(uid); // a new sketch, not read since its creation
  }
  if (entry == nullptr || !entry->isAnySketch()) {
    return;
  }
  // Where sketch mode showed it (mitcad#4478): saved with the design for a
  // sketch without links of a component placed several times, so that it
  // is drawn there after Save and Open too. Run before the edit's steps
  // are merged: one undo step with the edit.
  const QString place = sketch_place::placeToKeep(m_snapshot, *entry, m_sketchOccurrence);
  if (place.isEmpty() || place == entry->place) {
    return;
  }
  if (runCommand({{QStringLiteral("cmd"), QStringLiteral("set_sketch_place")},
                  {QStringLiteral("sketch"), uid},
                  {QStringLiteral("occurrence"), place}})) {
    qDebug().noquote() << QStringLiteral("Sketch %1 kept at %2").arg(entry->name, place);
  }
}

bool MainWindow::sketchDrawnAt(const QString& occurrence) const {
  return sketch_place::drawnHere(m_snapshot, m_isolation, occurrence);
}

QString MainWindow::sketchEditOccurrence(const QString& uid, const QString& picked) const {
  // A new sketch is not in the snapshot yet: it went into the active
  // component.
  const DocumentSnapshot::Feature* entry = m_snapshot.feature(uid);
  const QString component = entry != nullptr ? entry->component : m_snapshot.activeComponent;
  const QString first = m_snapshot.firstOccurrence(component);
  if (first.isEmpty()) {
    return QString(); // the root's sketch
  }
  try {
    const QJsonObject sketch = queryObject({{QStringLiteral("query"), QStringLiteral("sketch")},
                                            {QStringLiteral("uid"), uid}});
    const QString target =
        sketch.value(QStringLiteral("plane_link")).toObject().value(QStringLiteral("target")).toString();
    if (!target.isEmpty() && m_snapshot.occurrenceComponent(target) == component) {
      return target;
    }
  } catch (const std::exception&) {
    // A sketch just taken back: its component's first occurrence.
  }
  if (!picked.isEmpty() && m_snapshot.occurrenceComponent(picked) == component) {
    return picked;
  }
  // Edit Sketch without a plane link: where the finished sketch is drawn
  // (mitcad#4455), where it was made or inside the isolation.
  return sketch_place::drawnAt(m_snapshot, m_isolation, component, sketchMadeAt(uid));
}

TopoDS_Shape MainWindow::sketchFace(const QString& uid) const {
  try {
    const QJsonObject sketch = queryObject({{QStringLiteral("query"), QStringLiteral("sketch")},
                                            {QStringLiteral("uid"), uid}});
    const QJsonObject plane = sketch.value(QStringLiteral("plane")).toObject();
    SelectionItem face{SelectKind::Face, plane.value(QStringLiteral("body")).toString(),
                       plane.value(QStringLiteral("face")).toString(), QString()};
    if (face.owner.isEmpty() || face.name.isEmpty()) {
      return TopoDS_Shape(); // a plane, or a face of any body
    }
    const QJsonValue link = sketch.value(QStringLiteral("plane_link"));
    face.occurrence =
        link.isObject() ? link.toObject().value(QStringLiteral("source")).toString() : m_sketchOccurrence;
    return itemShape(face);
  } catch (const std::exception&) {
    return TopoDS_Shape();
  }
}

gp_Trsf MainWindow::sketchPlacement(const QString& uid) const {
  return placementOf(placingOccurrence(uid)).Transformation();
}

QString MainWindow::sketchOccurrence(const QString& uid) const { return placingOccurrence(uid); }

void MainWindow::logEditedSketchPlace() {
  const QString uid = editingSketchUid();
  if (m_mode != Mode::Sketch || uid.isEmpty()) {
    return;
  }
  // The origin where the controller has it, with its dimensions and
  // constraints, and where showSketches places the curves.
  gp_Pnt overlay;
  gp_Trsf loaded;
  if (m_sketch3d != nullptr && m_sketch3d->isActive()) {
    if (!m_sketch3d->model().hasFrame) {
      return;
    }
    overlay = m_sketch3d->designOrigin();
    loaded = m_sketch3d->designPlacement();
  } else {
    overlay = m_sketch->model().frame.origin;
    loaded = m_sketch->designPlacement();
  }
  const gp_Pnt curves = overlay.Transformed(sketchPlacement(uid) * loaded.Inverted());
  const auto text = [](const gp_Pnt& p) {
    const auto number = [](double v) { return QString::number(std::abs(v) < 5e-4 ? 0.0 : v, 'f', 3); };
    return QStringLiteral("(%1, %2, %3)").arg(number(p.X()), number(p.Y()), number(p.Z()));
  };
  const QString line =
      QStringLiteral("Edited sketch %1 in the design: curves from %2, dimensions from %3").arg(uid, text(curves), text(overlay));
  if (line != m_loggedEditedSketchPlace) {
    m_loggedEditedSketchPlace = line;
    qDebug().noquote() << line;
  }
}

bool MainWindow::modelReadableNow() { return !m_documentSession->busy() || m_documentSession->yieldBackgroundJob(); }

bool MainWindow::documentFreeNow() const {
  return !m_documentSession->busy() || (!modelBusy() && m_documentSession->yieldBackgroundJob());
}

bool MainWindow::queryInBackground(const QJsonObject& query, const BackgroundRead& read, QObject* context,
                                   const BackgroundDone& done) {
  if (modelBusy()) {
    return false;
  }
  return m_documentSession->queryAsync(
      QStringLiteral("body geometry"), query, read, context,
      [done](const DocumentSession::AsyncResult& outcome) { done(outcome.succeeded(), outcome.cancelled ? QString() : outcome.error); });
}

QString MainWindow::bodyOccurrence(const QString& body) const {
  const auto entry = m_snapshot.bodies.constFind(body);
  return entry != m_snapshot.bodies.cend() ? m_snapshot.firstOccurrence(entry->component) : QString();
}

// As showDatums places it: the origin's where the active component's
// first occurrence places it (mitcad#3322).
QString MainWindow::datumOccurrence(const QString& datum) const {
  return kOriginDatums.contains(datum) ? originOccurrence() : placingOccurrence(datum);
}

QString MainWindow::originOccurrence() const { return component_origin::drawnAt(m_snapshot); }

gp_Pnt MainWindow::originPlace() const {
  const QString occurrence = originOccurrence();
  return occurrence.isEmpty() ? gp::Origin()
                              : gp_Pnt(placementOf(occurrence).Transformation().TranslationPart());
}

// A Construct command's preview where showDatums places the finished datum
// (mitcad#1029): a new datum goes into the active component.
gp_Trsf MainWindow::datumPlacement(const QString& datum) const {
  if (!datum.isEmpty() && m_snapshot.feature(datum) != nullptr) {
    return placementOf(placingOccurrence(datum)).Transformation();
  }
  return placementOf(m_snapshot.firstOccurrence(m_snapshot.activeComponent)).Transformation();
}

// The shown sketches (the browser's light bulbs, else the default rule:
// DocumentSnapshot::featureShown), the one being edited, and those a
// command shows for its time (mitcad#546), drawn lighter while their light
// bulbs are off.
void MainWindow::showSketches() {
  // Planar and 3D sketches alike (mitcad#1524).
  QStringList sketches;
  const QString editedUid = editingSketchUid();
  if (!editedUid.isEmpty()) {
    sketches << editedUid;
  }
  // Each shown 2D sketch's entity shapes kept from its last refresh
  // (mitcad#4813, every shown sketch's since mitcad#4966): only the
  // entities whose signature changed are built again. The signature has
  // everything an entity's shape is made from (sketchEntities).
  const bool planarEdit = !editedUid.isEmpty() && m_sketch->isActive() && m_sketch->uid() == editedUid;
  // A held drag's step (mitcad#4813): sketch.drag changes the edited sketch
  // only, and the timeline marker stands just after it while it is edited
  // (editSketch), so every other sketch shown comes before it and stays as
  // it was. Their entities are kept as the last refresh made them (placed,
  // styled, with their face colours), and so are the dimensions shown of
  // finished sketches; only the edited sketch is read and drawn again. The
  // drop's refresh, no longer held, builds them all.
  const bool held = planarEdit && m_sketch->draggingGeometry();
  std::vector<SketchEntityDisplay> others;
  std::optional<QColor> editedFaceColor;
  if (held) {
    // All of them, also the construction curves Hide construction geometry
    // of finished sketches leaves out of the view (mitcad#5841).
    const std::vector<SketchEntityDisplay>& before =
        m_sketchDisplayFull.empty() ? m_sketchDisplay : m_sketchDisplayFull;
    for (const SketchEntityDisplay& entity : before) {
      if (entity.sketch != editedUid) {
        others.push_back(entity);
      } else if (!editedFaceColor) {
        editedFaceColor = entity.faceColor;
      }
    }
  } else {
    for (const DocumentSnapshot::Feature& feature : std::as_const(m_snapshot.features)) {
      if (feature.isAnySketch() && feature.succeeded() &&
          sketchShown(feature.uid) && !sketches.contains(feature.uid)) {
        sketches << feature.uid;
      }
    }
  }
  m_sketchEntitiesBuilt.clear();
  std::vector<SketchEntityDisplay> entities;
  QStringList shown;
  QHash<QString, WholeSketchShown> whole; // m_sketchDisplayWhole's sketches (mitcad#5335)
  QStringList placedAt; // the finished sketches of components and their occurrences (mitcad#4455)
  // The shaded colour of the face a sketch lies on (mitcad#2034): the
  // view draws the fully constrained curves' halos over a dark face only,
  // on a light background. The appearances read once, when a shown sketch
  // lies on a face.
  bool looksRead = false;
  QHash<QString, QColor> appearanceColors;
  QHash<QString, QJsonObject> bodyLooks;
  const auto faceColorOf = [&](const QString& sketch) {
    if (isSpatialSketch(sketch)) {
      return QColor();
    }
    const QJsonObject plane =
        queryObject({{QStringLiteral("query"), QStringLiteral("sketch")}, {QStringLiteral("uid"), sketch}})
            .value(QStringLiteral("plane"))
            .toObject();
    const QString body = plane.value(QStringLiteral("body")).toString();
    const QString face = plane.value(QStringLiteral("face")).toString();
    if (body.isEmpty() || face.isEmpty()) {
      return QColor(); // a construction or origin plane
    }
    if (!looksRead) {
      looksRead = true;
      // Only the appearances the bodies and their faces use (mitcad#4367),
      // not the whole library at each refresh of a sketch on a face.
      QSet<QString> used;
      for (const QJsonValue& value : queryArray(QStringLiteral("bodies"))) {
        const QJsonObject look = value.toObject();
        bodyLooks.insert(look.value(QStringLiteral("uid")).toString(), look);
        used.insert(shownBodyAppearance(look));
        for (const QJsonValue& faceLook : look.value(QStringLiteral("face_appearances")).toArray()) {
          used.insert(faceLook.toObject().value(QStringLiteral("appearance")).toString());
        }
      }
      used.remove(QString());
      if (!used.isEmpty()) {
        QStringList ids(used.cbegin(), used.cend());
        ids.sort();
        const QJsonArray listed = query({{QStringLiteral("query"), QStringLiteral("appearances")},
                                         {QStringLiteral("ids"), QJsonArray::fromStringList(ids)}})
                                      .toArray();
        for (const Appearance& appearance : appearancesOf(listed)) {
          appearanceColors.insert(appearance.id, appearance.displayColor);
        }
      }
    }
    const QJsonObject look = bodyLooks.value(body);
    // The body's appearance, else the default look (an unknown id too).
    QColor color = appearanceColors.value(shownBodyAppearance(look), viewColor(ColorRole::Body, false));
    // A face appearance on the face itself (mitcad#53), the later one
    // where two name it.
    const QJsonArray faceLooks = look.value(QStringLiteral("face_appearances")).toArray();
    if (!faceLooks.isEmpty()) {
      if (const auto shape = idleDocument().body_shape(utf8(body))) {
        const std::vector<int> under = shape->find_faces(utf8(face));
        for (const QJsonValue& value : faceLooks) {
          const QJsonObject faceLook = value.toObject();
          bool named = false;
          for (const QJsonValue& name : faceLook.value(QStringLiteral("faces")).toArray()) {
            for (const int index : shape->find_faces(utf8(name.toString()))) {
              named = named || std::find(under.begin(), under.end(), index) != under.end();
            }
          }
          if (named) {
            color = appearanceColors.value(faceLook.value(QStringLiteral("appearance")).toString(),
                                           viewColor(ColorRole::Body, false));
          }
        }
      }
    }
    return color;
  };
  for (const QString& sketch : sketches) {
    try {
      SketchShapeCache& cache = m_shownSketchShapes[sketch];
      takeRollSketchShapes(sketch, cache); // made in the roll's job (mitcad#5714)
      // The sketch read and its entities' records and signatures made
      // (mitcad#4966: where a dense drawing's refresh goes).
      ScopedTiming records("sketch entity records");
      std::vector<SketchEntityDisplay> some = sketchDisplay(sketch, &cache);
      records.setDetail(QStringLiteral("%1, %2 entities, %3 built")
                            .arg(sketch)
                            .arg(static_cast<qulonglong>(some.size()))
                            .arg(cache.built));
      records.finish();
      if (planarEdit && sketch == editedUid) {
        m_sketchEntitiesBuilt =
            QStringLiteral("%1 %2 of %3 built").arg(sketch).arg(cache.built).arg(cache.built + cache.kept);
      }
      // The edited sketch's projected points and curves the Sketch
      // Palette's filter hides (mitcad#3239): not drawn, so not picked.
      const bool projectedLeftOut =
          sketch == editedUid && m_sketch->isActive() && m_sketch->uid() == sketch && !m_sketch->projectedShown();
      if (projectedLeftOut) {
        const sketch::SketchModel& edited = m_sketch->model();
        some.erase(std::remove_if(some.begin(), some.end(),
                                  [&edited](const SketchEntityDisplay& entity) {
                                    return sketch::projectedEntity(edited, entity.id);
                                  }),
                   some.end());
      }
      // A held drag's step keeps the face's colour (the bodies and their
      // appearances do not change in it).
      const QColor faceColor = held && sketch == editedUid && editedFaceColor ? *editedFaceColor : faceColorOf(sketch);
      // Every shown sketch tells how constrained it is, edited or not
      // (mitcad#286): entering or leaving its edit keeps its colours.
      // A component's sketch where its occurrence places it.
      const QString occurrence = placingOccurrence(sketch);
      QString placed;
      TopLoc_Location placement;
      if (!occurrence.isEmpty()) {
        // The component's occurrence hidden, or isolated out (mitcad#4455):
        // its sketches are not drawn, but the edited one is, where its
        // dimensions and constraints are (mitcad#1194).
        const bool edited = sketch == editedUid;
        if (!edited && !sketchDrawnAt(occurrence)) {
          continue;
        }
        if (!edited) {
          placedAt << QStringLiteral("%1 at %2").arg(sketch, occurrence);
        }
        placement = placementOf(occurrence);
        const gp_Trsf& trsf = placement.Transformation();
        for (int row = 1; row <= 3; ++row) {
          for (int column = 1; column <= 4; ++column) {
            placed += QStringLiteral(" %1").arg(trsf.Value(row, column), 0, 'g', 17);
          }
        }
      }
      // Shown only for a command (mitcad#546): lighter, as it hides again.
      const bool temporary = sketch != editedUid && m_commandSketches.temporary(sketch, m_snapshot.isDrawn(sketch));
      // A block edited in place (mitcad#2110): the rest of the sketch faint,
      // the block's own geometry and what the edit makes as usual.
      const sketch::BlockInstanceData* openBlock =
          m_mode == Mode::Sketch && sketch == editedUid && m_sketch->uid() == sketch ? m_sketch->openInstance() : nullptr;
      // The signature also has how the entity is drawn and placed: one of
      // four endings, made once per sketch (mitcad#5335; once per entity
      // before, 50 192 times for a dense drawing at each refresh).
      const auto ending = [&placed](bool constrained, bool faded) {
        return QStringLiteral("|%1|%2|%3").arg(constrained ? 1 : 0).arg(placed).arg(faded ? 1 : 0);
      };
      const std::array<QString, 4> endings{ending(false, false), ending(false, true), ending(true, false),
                                           ending(true, true)};
      // Each entity given its face's color, its place and its signature's
      // ending on all cores (mitcad#6489: for a dense drawing's 50 192, one
      // by one in three rounds, and the list then copied once more, a tenth
      // of a second of each refresh). Each task writes its own entities only.
      static constexpr std::size_t kBlock = 512;
      sharedLoop(
          some.size(), kBlock,
          [&some, &faceColor, &occurrence, &placement, &endings, openBlock, temporary](std::size_t from,
                                                                                       std::size_t to) {
            for (std::size_t at = from; at < to; ++at) {
              SketchEntityDisplay& entity = some[at];
              entity.faceColor = faceColor;
              if (!occurrence.isEmpty()) {
                entity.shape = entity.shape.Moved(placement);
                entity.occurrence = occurrence;
              }
              const bool faint = openBlock != nullptr && !openBlock->entities.contains(entity.id) &&
                                 (entity.id.mid(1).toInt() < openBlock->since || openBlock->beside.contains(entity.id));
              entity.temporary = temporary || faint;
              entity.signature += endings[(entity.constrained ? 2U : 0U) + (entity.temporary ? 1U : 0U)];
            }
          });
      // Made by the running command's applied preview (mitcad#6690): in
      // the preview's look until OK, in its own after it.
      if (sketch == editedUid) {
        for (SketchEntityDisplay& entity : some) {
          if (sketchItemPreviewed(entity.id)) {
            entity.previewed = true;
            entity.signature += QStringLiteral("|preview");
          }
        }
      }
      if (entities.empty()) {
        entities = std::move(some);
      } else {
        entities.insert(entities.end(), std::make_move_iterator(some.begin()), std::make_move_iterator(some.end()));
      }
      shown << sketch;
      // All its entities, where they are drawn (itemShape, mitcad#5335): in
      // its own place, or placed by its occurrence (mitcad#5833).
      if (!projectedLeftOut) {
        whole.insert(sketch, WholeSketchShown{occurrence, occurrence.isEmpty() ? gp_Trsf()
                                                                               : m_placements.value(occurrence)});
      }
    } catch (const std::exception&) {
      // A sketch that was just taken back.
    }
  }
  if (held) {
    // After the edited sketch's, in the order the last refresh had them.
    m_sketchEntitiesBuilt +=
        QStringLiteral(", held drag: %1 of other sketches kept").arg(static_cast<qulonglong>(others.size()));
    entities.insert(entities.end(), others.begin(), others.end());
  }
  // The construction curves of the sketches not edited left out while
  // Preferences › Sketch says so (mitcad#5841).
  setShownSketchEntities(std::move(entities));
  // The sketches a whole sketch's highlight takes from here while the
  // document stays at this revision (itemShape, mitcad#5335); none after a
  // held drag's step, which keeps the other sketches' entities as the last
  // refresh read them.
  m_sketchDisplayWhole.clear();
  m_sketchDisplayRevision = -1;
  if (!held) {
    try {
      m_sketchDisplayRevision = documentRevision();
      m_sketchDisplayWhole = whole;
    } catch (const std::exception&) {
      // Read again by the highlight.
    }
  }
  if (held) {
    return; // the sketches shown, their places and dimensions as they were
  }
  // The shapes of sketches no longer shown are not kept (mitcad#4966).
  for (auto it = m_shownSketchShapes.begin(); it != m_shownSketchShapes.end();) {
    if (sketches.contains(it.key())) {
      ++it;
    } else {
      it = m_shownSketchShapes.erase(it);
    }
  }
  logSketch3dEntities(); // where an edited 3D sketch's are (mitcad#1524)
  // For UI tests: whose curves the view shows, when that changes.
  const QString logged = shown.join(QStringLiteral(", "));
  if (logged != m_loggedSketches) {
    m_loggedSketches = logged;
    qDebug().noquote() << QStringLiteral("Sketches shown: %1")
                              .arg(logged.isEmpty() ? QStringLiteral("none") : logged);
  }
  // And where the finished sketches of components are drawn (mitcad#4455),
  // "Sketches placed: F3 at O2".
  const QString placed = placedAt.join(QStringLiteral(", "));
  if (placed != m_loggedSketchPlaces) {
    m_loggedSketchPlaces = placed;
    qDebug().noquote() << QStringLiteral("Sketches placed: %1")
                              .arg(placed.isEmpty() ? QStringLiteral("none") : placed);
  }
  ScopedTiming dimensions("sketch dimensions shown"); // mitcad#4966
  showSketchDimensions();
}

// Show Dimensions of a sketch's row (mitcad#1772): a planar sketch with it
// on, drawn now (its light bulb on, its kind and folder shown, evaluated)
// at its component's shown occurrence and not edited, has its dimensions
// drawn where showSketches draws its curves. The edited sketch's follow
// the palette's Show dimensions instead. While a command's active input
// picks profiles none are drawn, so their labels do not cover the profiles
// (GitHub mitcad/Mitcad#1844, mitcad#5900); the rows keep their setting and
// the labels come back when the input or the command ends.
void MainWindow::showSketchDimensions() {
  if (m_shownDimensions == nullptr) {
    return;
  }
  std::vector<sketch::ShownSketch> sketches;
  const auto give = [this](std::vector<sketch::ShownSketch> shown, const QString& noneReason) {
    m_shownDimensions->setSketches(std::move(shown), sketch::SketchController::lengthScaleOf(m_snapshot.lengthUnit),
                                   m_snapshot.lengthUnit, static_cast<int>(m_sketch->dimensionTextMode()),
                                   m_snapshot.sketchNumbers.length, m_snapshot.lengthDisplay,
                                   m_snapshot.sketchNumbers.angle, noneReason);
  };
  if (m_profilePick) {
    give(std::move(sketches), QStringLiteral("profile pick"));
    return;
  }
  const QString edited = editingSketchUid();
  for (const QString& uid : std::as_const(m_snapshot.sketchDimensions)) {
    const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
    if (feature == nullptr || !feature->isSketch() || !feature->succeeded() || uid == edited ||
        !m_snapshot.isDrawn(uid)) {
      continue;
    }
    const QString occurrence = placingOccurrence(uid);
    if (!sketchDrawnAt(occurrence)) {
      continue; // its component's occurrence is hidden, or isolated out (mitcad#4455)
    }
    try {
      sketch::ShownSketch shown;
      if (!shown.model.load(
              queryObject({{QStringLiteral("query"), QStringLiteral("sketch")}, {QStringLiteral("uid"), uid}}))) {
        continue;
      }
      if (!occurrence.isEmpty()) {
        // Its frame in the design, where the view shows the component.
        const gp_Trsf placement = placementOf(occurrence).Transformation();
        shown.model.frame.origin.Transform(placement);
        shown.model.frame.x_axis.Transform(placement);
        shown.model.frame.y_axis.Transform(placement);
        if (shown.model.surface) {
          shown.model.surface->transform(placement); // a curved face's (mitcad#1768)
        }
      }
      shown.uid = uid;
      shown.name = feature->name;
      sketches.push_back(std::move(shown));
    } catch (const std::exception&) {
      // A sketch that was just taken back.
    }
  }
  give(std::move(sketches), QString());
}

void MainWindow::editShownDimension(const QString& sketch, const QString& dimension) {
  if (m_mode != Mode::Idle) {
    return;
  }
  editFeature(sketch);
  if (m_mode == Mode::Sketch && m_sketch->isActive() && m_sketch->uid() == sketch) {
    // Its value editor where sketch mode draws it, with the palette's Show
    // dimensions on, also when it was off.
    if (!m_sketch->showDimensions()) {
      m_sketch->setShowDimensions(true);
    }
    m_sketch->editDimension(dimension);
  }
}

SelectKind MainWindow::datumKind(const QString& type) {
  if (type == QStringLiteral("plane")) {
    return SelectKind::Plane;
  }
  if (type == kCurvePlacesType) {
    return SelectKind::Feature; // a construction curve (mitcad#3075)
  }
  return type == QStringLiteral("axis") ? SelectKind::Axis : SelectKind::Point;
}

void MainWindow::showDatums() {
  std::vector<DatumDisplay> datums;
  ScopedTiming timing("datums query");
  const QJsonArray all =
      query({{QStringLiteral("query"), QStringLiteral("datums")}, {QStringLiteral("origin"), true}})
          .toArray();
  timing.finish();
  // The origin while Create Sketch asks for a plane or its light bulb is
  // on; construction features unless hidden. View › Show leaves out the
  // origins or the construction geometry of the whole design whatever the
  // light bulbs say (mitcad#1287); Create Sketch's plane pick still shows
  // the origin planes.
  const bool origin = m_originVisible || (m_originShown && m_snapshot.showOrigins);
  // Preferences › Sketch's Hide planes while sketching (mitcad#3315).
  const bool hidePlanes = sketchHidesPlanes();
  const bool picks = qEnvironmentVariableIsSet("MITCAD_LOG_PICKS");
  QVector<QJsonObject> logged;
  QStringList construction; // for UI tests: the construction datums drawn
  // The origin a click picks is the active component's own, as the model
  // reads "xy" and the others (mitcad#3322): drawn where the component's
  // first occurrence places it, where its sketches are shown
  // (sketchEditOccurrence), and picked there; the root's own stays drawn,
  // pale and not pickable. Empty: the root is active, the origin at the
  // design's.
  const QString originAt = originOccurrence();
  const gp_Trsf originPlacement = originAt.isEmpty() ? gp_Trsf() : placementOf(originAt).Transformation();
  QStringList originPlaces; // for UI tests: where the origin's planes are drawn
  // The origins the eyes of occurrences' Origin folders draw (mitcad#6001):
  // each of a component that is not active, where its occurrence places
  // it, pale and not picked, as the root's own while another component is
  // active; only while the origin is drawn at all (drawnByEye asks the
  // root's Origin folder and View › Show › Origins too).
  const QStringList eyeOrigins = component_origin::eyeDrawnOccurrences(m_snapshot);
  QHash<QString, QStringList> eyeOriginPlaces; // for UI tests, by occurrence
  m_browserDatums.clear();
  m_browserDatums.reserve(all.size());
  for (const QJsonValue& value : all) {
    const QJsonObject datum = value.toObject();
    const QString uid = datum.value(QStringLiteral("uid")).toString();
    m_browserDatums.insert(uid, datum);
    const bool originDatum = kOriginDatums.contains(uid);
    if (originDatum ? !origin : !m_snapshot.featureShown.value(uid, true) || !m_snapshot.isPlaced(uid)) {
      continue; // (a removed component's too, mitcad#8216)
    }
    if (m_constructionHidden) {
      continue; // an input that takes none hides them (mitcad#394)
    }
    const DocumentSnapshot::Feature* feature = originDatum ? nullptr : m_snapshot.feature(uid);
    // View › Show (mitcad#1287), with the kinds hidden in the occurrence
    // where it is drawn and above it (mitcad#5530).
    if (feature != nullptr && m_snapshot.kindHidden(*feature, placingOccurrence(uid))) {
      continue;
    }
    const SelectKind kind = datumKind(datum.value(QStringLiteral("type")).toString());
    if (hidePlanes && kind == SelectKind::Plane &&
        !(feature != nullptr && feature->type == QStringLiteral("coordinate_system"))) {
      // A 2D sketch is edited (mitcad#3315): the origin's and the
      // construction planes' squares are left out, the light bulbs kept; a
      // coordinate system's triad stays.
      continue;
    }
    // The origin as Preferences draws it, construction geometry at the size
    // its handles set (mitcad#1748), else fitted to what it is made from
    // (mitcad#1827).
    DatumDisplay display{uid, kind, originDatum ? originShape(datum) : drawnDatumShape(datum, datumDisplaySize(datum))};
    logDrawnDatum(uid, datum);
    if (originDatum && !originAt.isEmpty()) {
      // The root's own, pale and not pickable (mitcad#3322).
      DatumDisplay root = display;
      root.dimmed = true;
      datums.push_back(root);
    }
    if (originDatum) {
      for (const QString& at : eyeOrigins) {
        // Drawn by the occurrence's Origin folder's eye (mitcad#6001): in
        // the Origin planes preference's style and size, where `at` places
        // the component's origin, pale and not pickable, so that a click
        // takes what is behind it.
        DatumDisplay byEye = display;
        byEye.dimmed = true;
        placeDatumDisplay(byEye, at, true);
        datums.push_back(byEye);
        if (kind == SelectKind::Plane) {
          const gp_Trsf placement = placementOf(at).Transformation();
          const gp_Pnt point = pointOf(datum.value(QStringLiteral("origin"))).Transformed(placement);
          const gp_Dir normal = gp_Dir(vectorOf(datum.value(QStringLiteral("normal")))).Transformed(placement);
          const auto number = [](double value) {
            return QString::number(std::abs(value) < 5e-7 ? 0.0 : value, 'f', 6);
          };
          eyeOriginPlaces[at] << QStringLiteral("%1 origin (%2, %3, %4), normal (%5, %6, %7)")
                                     .arg(uid, number(point.X()), number(point.Y()), number(point.Z()),
                                          number(normal.X()), number(normal.Y()), number(normal.Z()));
        }
      }
    }
    if (originDatum && kind == SelectKind::Plane && origin) {
      const gp_Pnt at = pointOf(datum.value(QStringLiteral("origin"))).Transformed(originPlacement);
      const gp_Dir normal = gp_Dir(vectorOf(datum.value(QStringLiteral("normal")))).Transformed(originPlacement);
      const auto number = [](double value) {
        return QString::number(std::abs(value) < 5e-7 ? 0.0 : value, 'f', 6);
      };
      originPlaces << QStringLiteral("%1 origin (%2, %3, %4), normal (%5, %6, %7)")
                          .arg(uid, number(at.X()), number(at.Y()), number(at.Z()), number(normal.X()),
                               number(normal.Y()), number(normal.Z()));
    }
    const QString occurrence = originDatum ? originAt : placingOccurrence(uid);
    if (!originDatum && !occurrence.isEmpty() && !m_snapshot.isOccurrenceShown(occurrence)) {
      continue; // the component's occurrence is hidden
    }
    placeDatumDisplay(display, occurrence, originDatum);
    if (!originDatum && keepsScreenSize(datum)) {
      // Keep Screen Size (mitcad#4634): at a size on the screen about the
      // middle of where it is drawn in millimetres.
      placeScreenDatum(display, datum, occurrence);
    }
    if (feature != nullptr && feature->type == QStringLiteral("coordinate_system")) {
      // A coordinate system (mitcad#1775): a small triad, its X, Y and Z in
      // the axes' colours, each line picking the frame (a plane).
      const TopLoc_Location placement =
          display.occurrence.isEmpty() ? TopLoc_Location() : placementOf(display.occurrence);
      for (int axis = 0; axis < 3; ++axis) {
        DatumDisplay line = display;
        line.axis = axis;
        line.shape = frameTriadShape(datum, datumDisplaySize(datum) / 2.0, axis);
        if (!line.shape.IsNull() && !display.occurrence.isEmpty()) {
          line.shape = line.shape.Moved(placement);
        }
        datums.push_back(line);
      }
    } else {
      datums.push_back(display);
    }
    if (originDatum ? origin : picks) {
      logged.append(datum);
    }
    if (feature != nullptr && feature->isConstruction()) {
      construction << (display.occurrence.isEmpty() ? feature->name
                                                    : QStringLiteral("%1 in %2").arg(feature->name, display.occurrence));
    }
  }
  // Intersection Curves (mitcad#1405): their curves drawn as lines, with
  // the construction geometry's light bulbs; a click picks the feature, which
  // a path input takes. An Isoparametric Curve's curves apart are drawn each
  // as a line of its own (featureCurveShape, mitcad#2522).
  const QJsonArray curves = query({{QStringLiteral("query"), QStringLiteral("feature_curves")}}).toArray();
  for (const QJsonValue& value : curves) {
    const QJsonObject curve = value.toObject();
    const QString uid = curve.value(QStringLiteral("uid")).toString();
    if (m_constructionHidden || !m_snapshot.featureShown.value(uid, true) || !m_snapshot.isPlaced(uid)) {
      continue;
    }
    const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
    if (feature != nullptr && m_snapshot.kindHidden(*feature, placingOccurrence(uid))) {
      continue; // View › Show's Curves, also in an occurrence (mitcad#5530)
    }
    DatumDisplay display{uid, SelectKind::Feature, featureCurveShape(curve)};
    display.occurrence = placingOccurrence(uid);
    // Picked as the curve (mitcad#1417): the sketch's Project and Intersect,
    // Rib and Web take it, not other features.
    display.geometry = featureCurveGeometry();
    // A cosmetic weld's runs are drawn in sight only (mitcad#8053).
    display.behindFaces = feature == nullptr || feature->type != QStringLiteral("weld");
    if (!display.occurrence.isEmpty()) {
      if (!m_snapshot.isOccurrenceShown(display.occurrence)) {
        continue;
      }
      if (!display.shape.IsNull()) {
        display.shape = display.shape.Moved(placementOf(display.occurrence));
      }
    }
    datums.push_back(display);
    if (picks && !display.shape.IsNull()) {
      // Where a click picks it, for UI tests (logDatumPlaces, mitcad#3075):
      // the points its first line is drawn through.
      const QJsonArray polylines = curve.value(QStringLiteral("polylines")).toArray();
      logged.append(QJsonObject{
          {QStringLiteral("uid"), uid},
          {QStringLiteral("type"), kCurvePlacesType},
          {QStringLiteral("points"), polylines.size() >= 2 ? polylines.first().toArray()
                                                           : curve.value(QStringLiteral("points")).toArray()}});
    }
    const QString name = feature != nullptr ? feature->name : uid;
    construction << (display.occurrence.isEmpty() ? name : QStringLiteral("%1 in %2").arg(name, display.occurrence));
  }
  // The joints drawn by their eyes (mitcad#4351): their frames' triads.
  appendDrawnJoints(datums);
  m_viewer->setDatums(datums);
  if (m_browserHoveredDatum.isValid()) {
    refreshBrowserDatumHover();
  }
  // For UI tests (mitcad#3322): where the origin a click picks is drawn,
  // the active component's at its occurrence or the design's, and its
  // planes' places in the design, when that changes.
  QString originPlace = QStringLiteral("none");
  if (origin && !m_constructionHidden) {
    originPlace = originAt.isEmpty()
                      ? QStringLiteral("the design's")
                      : QStringLiteral("%1's at %2, the root's pale")
                            .arg(m_snapshot.componentName(m_snapshot.activeComponent), originAt);
    if (!originPlaces.isEmpty()) {
      originPlace += QStringLiteral("; ") + originPlaces.join(QStringLiteral("; "));
    }
  }
  if (originPlace != m_loggedOriginPlace) {
    m_loggedOriginPlace = originPlace;
    qDebug().noquote() << QStringLiteral("Origin drawn: %1").arg(originPlace);
  }
  // For UI tests (mitcad#6001): the origins the occurrences' Origin
  // folders' eyes draw, each component's at its occurrence with its
  // planes' places in the design, when that changes ("Origins drawn by
  // their eyes: A's at O1, pale; xy origin (...), normal (...); ...").
  QStringList eyeDrawn;
  if (origin && !m_constructionHidden) {
    for (const QString& at : eyeOrigins) {
      QString line = QStringLiteral("%1's at %2, pale")
                         .arg(m_snapshot.componentName(m_snapshot.occurrenceComponent(at)), at);
      const QStringList places = eyeOriginPlaces.value(at);
      if (!places.isEmpty()) {
        line += QStringLiteral("; ") + places.join(QStringLiteral("; "));
      }
      eyeDrawn << line;
    }
  }
  const QString eyeOriginsLine = eyeDrawn.isEmpty() ? QStringLiteral("none") : eyeDrawn.join(QStringLiteral(" | "));
  if (eyeOriginsLine != m_loggedEyeOrigins) {
    m_loggedEyeOrigins = eyeOriginsLine;
    qDebug().noquote() << QStringLiteral("Origins drawn by their eyes: %1").arg(eyeOriginsLine);
  }
  // For UI tests (mitcad#1287): the construction planes, axes and points
  // the view draws, when they change.
  const QString constructionShown = construction.isEmpty() ? QStringLiteral("none") : construction.join(QStringLiteral(", "));
  if (constructionShown != m_loggedConstruction) {
    m_loggedConstruction = constructionShown;
    qDebug().noquote() << QStringLiteral("Construction shown: %1").arg(constructionShown);
  }
  // For UI tests (mitcad#739): whether the view shows the design's origin,
  // and the Origin folder's light bulb, when either changes. A sketch draws
  // its own origin and axes whatever these say.
  const QString originState = QStringLiteral("Design origin %1 in the view; the Origin folder's light bulb %2")
                                  .arg(origin && !m_constructionHidden ? QStringLiteral("shown") : QStringLiteral("hidden"),
                                       m_originShown ? QStringLiteral("on") : QStringLiteral("off"));
  if (originState != m_loggedOriginState) {
    m_loggedOriginState = originState;
    qDebug().noquote() << originState;
  }
  m_loggedDatums = logged;
  m_loggedDatumPlaces.clear();
  logDatumPlaces();
  // A selected construction plane's or axis's handles where it is drawn
  // now (mitcad#1748).
  updateDatumHandles();
  updatePlaneNormals(); // and its normal (mitcad#6564)
}

bool MainWindow::sketchHidesPlanes() const {
  // A 3D sketch keeps them: its Plane step picks a construction plane in
  // the view (Sketch3dController::takePickedPlane).
  const bool spatial = m_sketch3d != nullptr && m_sketch3d->isActive();
  return m_sketch != nullptr && m_sketch->isActive() && !spatial && sketch::hidePlanesWhileSketching();
}

void MainWindow::logDatumPlaces() {
  if (!uiPlacesLogged()) {
    return;
  }
  // Where a click picks each datum (the origin's while they are shown;
  // with MITCAD_LOG_PICKS also the construction features, at the first
  // place tried where a click would pick the datum now; a component's
  // "Datum F4 in O1 at x,y", where its occurrence places it), for UI tests.
  // Logged again when the camera comes to rest (the places move with it;
  // a place logged before the view was laid out is 0,0, mitcad#318).
  // Not while the view glides (an animated move, such as the origin's
  // planes moved clear of the cards as Create Sketch starts): the places
  // then are the move's start, wrong by the time a click lands
  // (mitcad#2248, a click at XY's old place picked nothing); the rest logs
  // them.
  if (m_viewer != nullptr && !m_viewer->ViewAnimation().IsNull() && !m_viewer->ViewAnimation()->IsStopped()) {
    return;
  }
  // A UI test that reads none of the places and measures how the view
  // answers leaves them out: a user's window makes none of these picks
  // (mitcad#5721, mitcad#6083).
  if (qEnvironmentVariable("MITCAD_LOG_DATUM_PLACES") == QLatin1String("0")) {
    return;
  }
  // (Timed, mitcad#6061: with MITCAD_LOG_PICKS every place tried is a pick.)
  ScopedTiming timing("datum places");
  QStringList lines;
  const bool picks = qEnvironmentVariableIsSet("MITCAD_LOG_PICKS");
  // The origin's planes and axes as large as they are drawn now (mitcad#1748:
  // with Size Screen, as many millimetres as their pixels take at this zoom).
  // Where the active component's origin is drawn (mitcad#3322).
  const double originSize = originModelSize(originPlace());
  const bool corner = m_originDisplay.style == OriginStyle::Corner;
  // Where only what a click takes is asked (OcctViewer::itemsAt).
  const auto onlyFirst = [](const SelectionItem&) { return false; };
  for (const QJsonObject& datum : std::as_const(m_loggedDatums)) {
    const QString uid = datum.value(QStringLiteral("uid")).toString();
    const SelectKind kind = datumKind(datum.value(QStringLiteral("type")).toString());
    const QString occurrence = datumOccurrence(uid);
    const bool ofOrigin = kOriginDatums.contains(uid);
    const bool curve = kind == SelectKind::Feature;
    const double size = ofOrigin || curve ? originSize : datumDisplaySize(datum);
    std::vector<gp_Pnt> candidates;
    std::optional<DrawnDatum> drawn = ofOrigin || curve ? std::nullopt : drawnDatum(datum);
    if (drawn && keepsScreenSize(datum)) {
      // Kept at a size on the screen (mitcad#4634): as many millimetres as
      // its pixels take at this zoom where it is drawn.
      const gp_Pnt placed = occurrence.isEmpty() ? drawn->centre
                                                 : drawn->centre.Transformed(placementOf(occurrence).Transformation());
      drawn->width = kOriginScreenPixels * m_viewer->modelPerPixel(placed);
      drawn->height = drawn->width;
    }
    if (curve) {
      // A construction curve (mitcad#3075): on its line, between the points
      // it is drawn through, from its middle out to its ends.
      const QJsonArray points = datum.value(QStringLiteral("points")).toArray();
      const int last = static_cast<int>(points.size()) - 1;
      if (last < 1) {
        continue;
      }
      for (const double fraction : {0.5, 0.35, 0.65, 0.2, 0.8, 0.1, 0.9}) {
        const int i = std::min(last - 1, static_cast<int>(fraction * last));
        const gp_Pnt from = pointOf(points.at(i));
        const gp_Pnt to = pointOf(points.at(i + 1));
        candidates.push_back(gp_Pnt((from.XYZ() + to.XYZ()) / 2.0));
      }
    } else if (kind == SelectKind::Plane && drawn && drawn->plane) {
      // A construction plane's rectangle where it is drawn (mitcad#1827),
      // away from its middle.
      const double ways[4][2] = {{1.0, 1.0}, {1.0, -1.0}, {-1.0, 1.0}, {-1.0, -1.0}};
      for (const double fraction : {0.3, 0.2, 0.1}) {
        for (const auto& way : ways) {
          candidates.push_back(drawn->centre.Translated(drawn->xAxis * (way[0] * drawn->width * fraction) +
                                                        drawn->yAxis * (way[1] * drawn->height * fraction)));
        }
      }
    } else if (kind == SelectKind::Axis && drawn && !drawn->plane) {
      // Along a construction axis's line where it is drawn (mitcad#1827).
      for (const double fraction : {0.4, 0.3, 0.2, 0.12, 0.06}) {
        for (const double sign : {1.0, -1.0}) {
          candidates.push_back(drawn->centre.Translated(drawn->xAxis * (sign * drawn->width * fraction)));
        }
      }
    } else if (kind == SelectKind::Plane && !ofOrigin) {
      // A construction plane's square, away from its middle.
      const gp_Pnt middle = pointOf(datum.value(QStringLiteral("origin")));
      const gp_Vec x = vectorOf(datum.value(QStringLiteral("x_axis")));
      const gp_Vec y = vectorOf(datum.value(QStringLiteral("y_axis")));
      for (const double fraction : {0.3, 0.2, 0.1}) {
        for (const gp_Vec& direction : {x + y, x - y, y - x, (x + y).Reversed()}) {
          candidates.push_back(middle.Translated(direction * (size * fraction)));
        }
      }
    } else if (kind == SelectKind::Plane) {
      const gp_Pnt planeOrigin = pointOf(datum.value(QStringLiteral("origin")));
      const gp_Dir normal(vectorOf(datum.value(QStringLiteral("normal"))));
      candidates = corner ? m_viewer->cornerPlanePickCandidates(planeOrigin, normal, size)
                          : m_viewer->planePickCandidates(planeOrigin, normal, size);
      candidates.insert(candidates.begin(), m_viewer->planePickPoint(planeOrigin, normal, size, corner));
    } else if (kind == SelectKind::Axis && ofOrigin && corner) {
      // The Corner style's axis: from the origin along its positive way,
      // past the planes (mitcad#1748), away from the planes' edges first.
      const gp_Pnt start = pointOf(datum.value(QStringLiteral("origin")));
      const gp_Vec along(positiveWay(gp_Dir(vectorOf(datum.value(QStringLiteral("direction"))))));
      for (const double fraction : {1.12, 1.18, 1.06, 0.9, 0.6, 0.3}) {
        candidates.push_back(start.Translated(along * (size * fraction)));
      }
    } else if (kind == SelectKind::Axis) {
      // Along the axis, nearer to its middle or the other way.
      const gp_Pnt middle = pointOf(datum.value(QStringLiteral("origin")));
      const gp_Vec along = vectorOf(datum.value(QStringLiteral("direction")));
      for (const double fraction : {0.4, 0.3, 0.2, 0.12, 0.06}) {
        for (const double sign : {1.0, -1.0}) {
          candidates.push_back(middle.Translated(along * (size * fraction * sign)));
        }
      }
    } else {
      candidates.push_back(pointOf(datum.value(QStringLiteral("point"))));
    }
    if (!occurrence.isEmpty()) {
      // In the component's coordinates: where the occurrence places them.
      const gp_Trsf placement = placementOf(occurrence).Transformation();
      for (gp_Pnt& candidate : candidates) {
        candidate.Transform(placement);
      }
    }
    // The first place that picks the datum where no other datum and no
    // edge lies (another may be selected and highlighted over it later,
    // and an edge a pixel away may win the click), else the first that
    // picks it. Tried at the whole pixel a click there hits.
    gp_Pnt at = candidates.front();
    bool found = false;
    // Not under the orientation cube, which takes a click there before the
    // view's picking does (mitcad#1030: the XY plane's place seen beside
    // the blocks lay under it, and the click turned the view).
    const QRect cube = m_viewer->overlayCubeArea();
    // Nor under a tutorial step's callout (mitcad#2311), a child of the
    // window over the view in either layout, which takes the click.
    const QRect callout = m_guide != nullptr ? m_guide->calloutRect() : QRect();
    // Whether a click takes the datum: what else lies there is asked only
    // then (mitcad#6227; most places in a dense assembly pick a body).
    const auto isDatum = [&](const SelectionItem& item) {
      return item.owner == uid && item.kind == kind && item.occurrence == occurrence;
    };
    const auto tryPlaces = [&](const std::vector<gp_Pnt>& places) {
      for (const gp_Pnt& candidate : places) {
        if (!picks) {
          break;
        }
        const QPoint widget = m_viewer->toWidget(candidate);
        // Nor under a card over the view, which takes the click too
        // (mitcad#1524: Create Sketch's kind row on the command card).
        if (cube.contains(widget) || m_viewer->isCovered(QPointF(widget)) ||
            (!callout.isNull() && callout.contains(m_viewer->mapTo(this, widget)))) {
          continue;
        }
        const std::vector<SelectionItem> items = m_viewer->itemsAt(QPointF(widget), isDatum);
        if (items.empty() || !isDatum(items.front())) {
          continue;
        }
        // A curve's place also clear of the sketches' curves and the other
        // construction curves.
        const bool alone = std::none_of(items.begin() + 1, items.end(), [&uid, curve](const SelectionItem& other) {
          return ((other.kind == SelectKind::Plane || other.kind == SelectKind::Axis ||
                   other.kind == SelectKind::Point || (curve && other.kind == SelectKind::Feature)) &&
                  other.owner != uid) ||
                 other.kind == SelectKind::Edge || (curve && other.kind == SelectKind::SketchCurve);
        });
        if (!found) {
          at = candidate;
          found = true;
        }
        if (alone) {
          at = candidate;
          break;
        }
      }
    };
    tryPlaces(candidates);
    if (picks && !found && kind == SelectKind::Plane && ofOrigin && !corner) {
      // None of them picks the plane: with a placement input's planes
      // behind the axes (mitcad#656), the axis seen along the diagonal
      // towards the eye covers them in an isometric view.
      std::vector<gp_Pnt> sides = m_viewer->planePickCandidates(
          pointOf(datum.value(QStringLiteral("origin"))), gp_Dir(vectorOf(datum.value(QStringLiteral("normal")))),
          size, true);
      if (!occurrence.isEmpty()) {
        const gp_Trsf placement = placementOf(occurrence).Transformation();
        for (gp_Pnt& side : sides) {
          side.Transform(placement);
        }
      }
      tryPlaces(sides);
    }
    const QPoint point = m_viewer->mapTo(window(), m_viewer->toWidget(at));
    const QString in = occurrence.isEmpty() ? QString() : QStringLiteral(" in ") + occurrence;
    // A construction curve's as "Curve F4 at x,y" (mitcad#3075).
    lines << QStringLiteral("%1 %2%3 at %4,%5")
                 .arg(curve ? QStringLiteral("Curve") : QStringLiteral("Datum"), uid, in)
                 .arg(point.x())
                 .arg(point.y());
    const DocumentSnapshot::Feature* feature = ofOrigin || curve ? nullptr : m_snapshot.feature(uid);
    if (picks && feature != nullptr && feature->type == QStringLiteral("coordinate_system")) {
      // Each line of a coordinate system's triad (mitcad#5469), "Datum F5
      // X line at x,y": along it from the origin, the first place whose
      // click picks that line.
      const gp_Pnt frameOrigin = pointOf(datum.value(QStringLiteral("origin")));
      const double length = datumDisplaySize(datum) / 2.0;
      const char* keys[] = {"x_axis", "y_axis", "normal"};
      const char* names[] = {"X", "Y", "Z"};
      for (int axis = 0; axis < 3; ++axis) {
        const gp_Vec along = vectorOf(datum.value(QLatin1String(keys[axis])));
        std::optional<QPoint> place;
        for (const double fraction : {0.7, 0.55, 0.85, 0.4}) {
          gp_Pnt candidate = frameOrigin.Translated(along * (length * fraction));
          if (!occurrence.isEmpty()) {
            candidate.Transform(placementOf(occurrence).Transformation());
          }
          const QPoint widget = m_viewer->toWidget(candidate);
          if (cube.contains(widget) || m_viewer->isCovered(QPointF(widget))) {
            continue;
          }
          const std::vector<SelectionItem> items = m_viewer->itemsAt(QPointF(widget), onlyFirst);
          if (!items.empty() && items.front().owner == uid && items.front().frameAxis == axis) {
            place = m_viewer->mapTo(window(), widget);
            break;
          }
        }
        if (place) {
          lines << QStringLiteral("Datum %1%2 %3 line at %4,%5")
                       .arg(uid, in, QLatin1String(names[axis]))
                       .arg(place->x())
                       .arg(place->y());
        }
      }
    }
  }
  if (picks) {
    lines << drawnJointPlaces(); // the joints drawn by their eyes (mitcad#4351)
  }
  // The origins the occurrences' Origin folders' eyes draw (mitcad#6001),
  // pale and not pickable: where each plane is drawn and what a click there
  // picks instead, "Eye origin xz in O1 at x,y picks nothing" (or what lies
  // behind it), for UI tests.
  if (picks && !m_constructionHidden && !sketchHidesPlanes()) {
    for (const QString& at : component_origin::eyeDrawnOccurrences(m_snapshot)) {
      const gp_Trsf placement = placementOf(at).Transformation();
      const double eyeSize = originModelSize(gp_Pnt(placement.TranslationPart()));
      for (const QString& uid : {QStringLiteral("xy"), QStringLiteral("xz"), QStringLiteral("yz")}) {
        const QJsonObject datum = m_browserDatums.value(uid);
        if (datum.isEmpty()) {
          continue;
        }
        const gp_Pnt place = m_viewer
                                 ->planePickPoint(pointOf(datum.value(QStringLiteral("origin"))),
                                                  gp_Dir(vectorOf(datum.value(QStringLiteral("normal")))), eyeSize,
                                                  corner)
                                 .Transformed(placement);
        const QPoint widget = m_viewer->toWidget(place);
        const std::vector<SelectionItem> items = m_viewer->itemsAt(QPointF(widget), onlyFirst);
        const QPoint point = m_viewer->mapTo(window(), widget);
        lines << QStringLiteral("Eye origin %1 in %2 at %3,%4 picks %5")
                     .arg(uid, at)
                     .arg(point.x())
                     .arg(point.y())
                     .arg(items.empty() ? QStringLiteral("nothing") : items.front().logDescription());
      }
    }
  }
  const QString text = lines.join(QLatin1Char('\n'));
  if (text == m_loggedDatumPlaces) {
    return;
  }
  m_loggedDatumPlaces = text;
  for (const QString& line : std::as_const(lines)) {
    qDebug().noquote() << line;
  }
}

void MainWindow::setOccurrencesHidden(const QStringList& occurrences) {
  if (occurrences == m_occurrencesHidden) {
    return;
  }
  m_occurrencesHidden = occurrences;
  qDebug().noquote() << (occurrences.isEmpty()
                             ? QStringLiteral("Occurrences shown again after the preview")
                             : QStringLiteral("Occurrences left out for the preview: %1").arg(occurrences.join(QStringLiteral(", "))));
  if (modelBusy()) {
    // Drawn once the job ends (mitcad#4533: OK's or the panel's end job),
    // with the list as it is then.
    whenIdle(this, [this] { showBodies(); });
    return;
  }
  showBodies();
}

void MainWindow::setConstructionHidden(bool hidden) {
  if (hidden == m_constructionHidden) {
    return;
  }
  m_constructionHidden = hidden;
  qDebug().noquote() << (hidden ? QStringLiteral("Construction geometry hidden for the command")
                                : QStringLiteral("Construction geometry shown again"));
  showDatums();
}

bool MainWindow::logPickPlaces(SelectFilter filter, bool again) {
  if (!(filter & (SelectKind::Face | SelectKind::Edge | SelectKind::Vertex | SelectKind::Profile | SelectKind::Body)) ||
      !qEnvironmentVariableIsSet("MITCAD_LOG_PICKS")) {
    m_pickPlacesDeferred = false;
    return false;
  }
  if (!m_viewer->pickPointsReady()) {
    m_pickPlacesDeferred = true;
    return false;
  }
  m_pickPlacesDeferred = false;
  // Where a click picks each face, edge, vertex, profile and body the
  // input takes, for UI tests (only on request: every item is tried in the
  // view); a body once, as "Pick body F3.b0/ at x,y" (mitcad#2544).
  // The points are clear of the cards over the view as they are now.
  // Only the items MITCAD_LOG_PICKS_ONLY names when it is set (mitcad#5736:
  // a test of a large assembly asks for the few it clicks).
  const std::vector<std::pair<SelectionItem, QPoint>> places =
      m_viewer->pickPoints(filter, OcctViewer::loggedPlacesWanted());
  // What the search cost (mitcad#5736), whatever it found: the UI tests'
  // logs show where the time of a slow step went.
  const OcctViewer::PickPointsCost& cost = m_viewer->lastPickPointsCost();
  const QString only = OcctViewer::loggedPlacesPattern();
  if (cost.items > 0 || !places.empty()) {
    // What the view picks were made of (mitcad#5772): the selector's own
    // picks and the edges' sight tests.
    const QString viewPicks = PickSearchNotes::viewPicks({cost.selectorMs, cost.trees, cost.treesMs, cost.orderingMs,
                                                          cost.mostUnderPixel, cost.sightTests, cost.sightMs,
                                                          cost.sharedPicks});
    qDebug().noquote() << QStringLiteral("Searched pick places: %1 found, %2 items, %3 wanted, %4 taken; %5 ms, "
                                         "%6 view picks in %7 ms%8, %9 pixels again, item tests %10 ms%11")
                              .arg(static_cast<qulonglong>(places.size()))
                              .arg(cost.items)
                              .arg(cost.wanted)
                              .arg(cost.taken)
                              .arg(cost.totalMs)
                              .arg(cost.picks)
                              .arg(cost.picksMs)
                              .arg(viewPicks)
                              .arg(cost.pixelsAgain)
                              .arg(cost.testsMs)
                              .arg(only.isEmpty() ? QString() : QStringLiteral(" (only %1)").arg(only));
  }
  // Picking suspended (a job), or nothing shown that the input takes: the
  // places logged before stay. With items it takes, none of them where a
  // click reaches it now (under a card, out of the view), the empty list is
  // logged: a place logged before is under the card, which took the click
  // (mitcad#7650).
  if (again && places.empty() && cost.taken == 0) {
    return false;
  }
  qDebug().noquote() << "Pick places:";
  for (const auto& [item, at] : places) {
    const QPoint point = m_viewer->mapTo(window(), at);
    qDebug().noquote() << QStringLiteral("Pick %1 %2/%3 at %4,%5")
                              .arg(SelectionItem::kindName(item.kind), item.owner, item.name)
                              .arg(point.x())
                              .arg(point.y());
    // Preserve the original diagnostic for existing scripts; repeated
    // component placements need an unambiguous point of their own.
    if (!item.occurrence.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Pick occurrence %1 %2/%3 in %4 at %5,%6")
                                .arg(SelectionItem::kindName(item.kind), item.owner, item.name, item.occurrence)
                                .arg(point.x())
                                .arg(point.y());
    }
  }
  return true;
}

bool MainWindow::refreshLoggedPickPlaces() {
  if (m_viewer == nullptr || !qEnvironmentVariableIsSet("MITCAD_LOG_PICKS")) {
    return false;
  }
  // A fit can be pending until the next paint without an active navigation
  // timer. Read pick places only after that camera has actually been fitted.
  m_viewer->settleCamera();
  if (m_mode == Mode::PickPlane && m_sketchPicksDeferred) {
    // Create Sketch's faces, not yet listed (logSketchPicks): wait for them.
    logSketchPicks();
    if (m_sketchPicksDeferred) {
      return false;
    }
  }
  logPickPlaces(m_pickPlacesFilter, true);
  // Only a list that cannot be read yet (navigation or pointer input still
  // pending) waits. With no active pick input (the command was cancelled)
  // or picking suspended by a job, nothing new is logged and the places
  // logged last stand, as before the refresh (mitcad#1943).
  return !m_pickPlacesDeferred;
}

bool MainWindow::logIdlePickPlaces() {
  if (m_viewer == nullptr || m_mode != Mode::Idle || !qEnvironmentVariableIsSet("MITCAD_LOG_PICKS")) {
    return false;
  }
  m_viewer->settleCamera();
  // Kept as the active places: a click-pick refreshes them (a command
  // started later sets its input's).
  // Profiles too: a hole's disc that Show profiles leaves unfilled still
  // hovers and picks (mitcad#2194).
  m_pickPlacesFilter =
      idleFilter() & (SelectKind::Face | SelectKind::Edge | SelectKind::Vertex | SelectKind::Profile);
  return logPickPlaces(m_pickPlacesFilter);
}

void MainWindow::inputActivated(SelectFilter filter) {
  // The construction curves of finished sketches, which Preferences › Sketch
  // may hide, drawn and pickable while the input takes sketch curves
  // (mitcad#5841): before the picks below are logged.
  followConstructionPicks(filter);
  // The 3D sketches' loops out of their sketch planes, for the inputs that
  // take them (mitcad#7383): drawn before the places below are logged too.
  followSpatialLoops(filter.testFlag(SelectKind::Profile) && m_mode == Mode::Command && m_session &&
                     m_session->activeTakesSpatialLoops());
  // The shown sketches' points drawn with their markers while the input
  // takes sketch points, also with Show sketch points off (mitcad#5963:
  // Hole's Place On and Sketch Points, the other place inputs), so that a
  // line's end point can be found to click; not in sketch mode, where the
  // edited sketch keeps the Sketch Palette's Show points.
  if (m_viewer != nullptr) {
    m_viewer->setSketchPointsTaken(bool(filter & SelectKind::SketchPoint) && editingSketchUid().isEmpty());
  }
  // Filament Change's To Object looks active while it takes the picks, not
  // after a panel row took them (mitcad#1800).
  followFilamentChangePicks();
  // Only Create Sketch's plane pick shows the origin whatever the Origin
  // folder's light bulb says (mitcad#844). A command's input that takes
  // construction geometry follows the light bulb (mitcad#1030): a hidden
  // origin stays hidden, so it covers no face to pick, and its planes,
  // axes and point are picked from the browser's Origin folder.
  const bool origin = m_mode == Mode::PickPlane && bool(filter & kConstructionGeometry);
  if (origin != m_originVisible) {
    m_originVisible = origin;
    showDatums();
  } else {
    // A placement input puts the planes behind the model and the axes
    // (mitcad#656): where a click picks a datum changes with the input, so
    // the places are tried again (logged only when they moved).
    logDatumPlaces();
  }
  // No Show Dimensions labels over the profiles while the input picks them
  // (mitcad#5900); back when another input, or none at the command's end or
  // cancel, takes over. Drawn again at once, not at the next scene refresh.
  const bool profilePick = filter.testFlag(SelectKind::Profile);
  if (profilePick != m_profilePick) {
    m_profilePick = profilePick;
    showSketchDimensions();
  }
  m_pickPlacesFilter = filter;
  logPickPlaces(filter);
  logSketchEntityPlaces();
  // The sketches' curves as Browser rows while it takes them (mitcad#1978).
  updateBrowserSketchCurves(filter);
  // The root's Origin folder rows selectable while the input takes another
  // component's origin, the assembly's own too (mitcad#6000).
  if (m_controller != nullptr) {
    const bool takes = m_mode == Mode::Command && m_session && m_session->activeTakesOtherOrigins();
    m_controller->browser()->setOtherOriginsTaken(takes && bool(filter & kConstructionGeometry));
  }
}

void MainWindow::refreshLoggedViewPlaces() {
  if (m_viewer == nullptr) {
    return;
  }
  m_viewer->settleCamera();
  logBodyPlaces();
  logMovedSketchEntityPlaces();
}

void MainWindow::logMovedSketchEntityPlaces() {
  // Not at each frame of a navigation, but where it ended (logBodyPlaces).
  if (!m_sketchPlacesFor || !m_viewer->isVisible() || m_viewer->isNavigating()) {
    return;
  }
  const auto placesFor =
      std::make_tuple(m_viewer->cameraChanges(), m_viewer->mapTo(window(), QPoint(0, 0)), m_viewer->size());
  if (*m_sketchPlacesFor != placesFor) {
    logSketchEntityPlaces();
  }
}

void MainWindow::logSketchEntityPlaces() {
  m_sketchPlacesFor.reset();
  if ((m_pickPlacesFilter & (SelectKind::SketchCurve | SelectKind::SketchPoint)) &&
      qEnvironmentVariableIsSet("MITCAD_LOG_PICKS")) {
    m_sketchPlacesFor =
        std::make_tuple(m_viewer->cameraChanges(), m_viewer->mapTo(window(), QPoint(0, 0)), m_viewer->size());
    // Where a click picks each sketch curve and point, for UI tests (only
    // on request, as the other pick places: mitcad#5659, every user ran it
    // at each such input): a curve's middle, else the nearest place along
    // it that nothing over the view takes the click at (a card, the
    // orientation cube's Pan and Zoom controls: 0.85.0-rc2's 3D sketch
    // curve lay under the Zoom control in the Windows build VM's window).
    // An entity whose edge has no curve is left out with a warning instead
    // of aborting the app (GitHub mitcad/Mitcad#1782).
    const auto clear = [this](const gp_Pnt& point) {
      return !m_viewer->isCovered(QPointF(m_viewer->toWidget(point)));
    };
    for (const SketchEntityDisplay& entity : m_sketchDisplay) {
      if (entity.shape.IsNull()) {
        continue;
      }
      const std::optional<gp_Pnt> pick = sketch::sketchEntityPickPoint(entity.shape, clear);
      if (!pick) {
        if (!sketch::edgesHaveCurves(entity.shape)) {
          qWarning().noquote() << QStringLiteral("Sketch entity %1/%2 has an edge without a curve: not logged")
                                      .arg(entity.sketch, entity.id);
        }
        continue;
      }
      const gp_Pnt at = *pick;
      const QPoint point = m_viewer->mapTo(window(), m_viewer->toWidget(at));
      qDebug().noquote() << QStringLiteral("Sketch entity %1/%2 at %3,%4")
                                .arg(entity.sketch, entity.id)
                                .arg(point.x())
                                .arg(point.y());
    }
  }
}

bool MainWindow::setParameterValue(const QString& name, double value) {
  bool known = false;
  for (const QJsonValue& parameter : queryArray(QStringLiteral("parameters"))) {
    known = known || parameter.toObject().value(QStringLiteral("name")).toString() == name;
  }
  if (!known) {
    return false;
  }
  return runModelCommand({{QStringLiteral("cmd"), QStringLiteral("set_parameter")},
                          {QStringLiteral("name"), name},
                          {QStringLiteral("value"), value}});
}

// ---------------------------------------------------------------------------
// The browser, the timeline and the parameters dialog (DocumentHost)

bool MainWindow::runModelCommand(const QJsonObject& command, QJsonObject* result) {
  if (m_documentSession->busy() && !m_documentSession->yieldBackgroundJob()) {
    if (m_drawingWorkspace != nullptr) {
      m_drawingWorkspace->stepDone(false);
    }
    return runCommand(command, result); // refused: the model is a job's
  }
  finishSheetSketchFor(QJsonArray{command});
  const QJsonObject before = bodyVolumes(*this);
  const bool ok = [this, &command, result] {
    // The refresh below is read in its job (mitcad#6624).
    const DocumentSession::AfterCommandScope after(*m_documentSession, DocumentSession::AfterCommand::Refresh);
    return runCommand(command, result);
  }();
  if (ok) {
    logVolumeChanges(*this, before);
  }
  // An agent's command may give the sheet of the title block being edited
  // another place (beforeAgentCommand, mitcad#6420).
  if (m_drawingWorkspace != nullptr) {
    m_drawingWorkspace->stepDone(ok);
  }
  refreshScene();
  return ok;
}

bool MainWindow::runModelCommands(const QJsonArray& commands, const QString& label) {
  return runModelCommandSteps(commands, label, false);
}

bool MainWindow::runModelCommandsAnswered(const QJsonArray& commands, const QString& label, QJsonObject& last) {
  return runCommandsAnswered(commands, label, last);
}

bool MainWindow::runPreviewCommand(const QJsonObject& command, QJsonObject* result) {
  // The dialog shows a refusal in its own details (mitcad#3715): a preview
  // that Cancel takes back leaves no error in the band; nor does a
  // previewed success put an earlier refusal right before OK.
  const QScopedValueRollback<bool> preview(m_previewCommand, true);
  return runModelCommand(command, result);
}

void MainWindow::commandApplied(const QJsonObject& command) {
  // The dialog's OK kept the previewed command: as its success outside a
  // preview (runCommand), the same command's earlier refusal on the same
  // target is put right.
  const QString subject = MessageLog::commandSubject(command);
  if (!subject.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Command applied: %1").arg(subject);
    resolveCommand(command);
  }
}

bool MainWindow::runNamedModelCommands(const QJsonArray& commands, const QString& label) {
  return runModelCommandSteps(commands, label, true);
}

bool MainWindow::runModelCommandsTelling(const QJsonArray& commands, const QString& label, bool named,
                                         const std::function<QString(int)>& lead) {
  return runModelCommandSteps(commands, label, named, nullptr, lead);
}

bool MainWindow::runModelCommandSteps(const QJsonArray& commands, const QString& label, bool nameSingle,
                                      QJsonObject* last, const std::function<QString(int)>& lead) {
  m_refusedCommand = -1;
  if (m_documentSession->busy() && !m_documentSession->yieldBackgroundJob()) {
    return commands.isEmpty() || runCommand(commands.first().toObject()); // refused
  }
  finishSheetSketchFor(commands);
  const QJsonObject before = bodyVolumes(*this);
  const UndoSteps steps = undoSteps();
  // What the steps put right, once all of them succeeded (mitcad#3715).
  QStringList succeeded;
  QStringList* const outer = m_heldResolves;
  const QScopedValueRollback<QStringList*> held(m_heldResolves, &succeeded);
  // What follows each step (mitcad#6624): the refresh after a single one
  // that is not named; else the next step, and after the last one maybe
  // merge_undo, whose job then reads for the refresh.
  const bool single = commands.size() == 1 && (!nameSingle || label.isEmpty());
  for (qsizetype step = 0; step < commands.size(); ++step) {
    const DocumentSession::AfterCommand next = single                       ? DocumentSession::AfterCommand::Refresh
                                               : step + 1 < commands.size() ? DocumentSession::AfterCommand::Step
                                                                            : DocumentSession::AfterCommand::LastStep;
    QJsonObject* const answer = step + 1 == commands.size() ? last : nullptr;
    const bool ran = [this, &commands, step, next, answer] {
      const DocumentSession::AfterCommandScope after(*m_documentSession, next);
      return runCommand(commands.at(step).toObject(), answer);
    }();
    if (!ran) {
      // A cancel takes back the whole step too: the model is as it was.
      const QString error = m_lastError;
      const bool cancelled = m_lastCancelled;
      // Taken back: nothing put right (`succeeded` is dropped).
      takeBack(steps);
      refreshScene();
      m_refusedCommand = cancelled ? -1 : static_cast<int>(step);
      if (cancelled) {
        showHint(tr("Computation canceled."));
      } else {
        if (lead) {
          m_nextStatusLead = lead(static_cast<int>(step)); // showFeatureStatus takes it
        }
        showError(error);
      }
      return false;
    }
  }
  // Several steps become one named `label`; one step is named so too when
  // asked (merge_undo of a single step renames it).
  steps.merge(label, nameSingle && !label.isEmpty());
  // The whole step succeeded: what its commands' earlier refusals were
  // about is put right, by the step around this one when it is nested.
  succeeded.removeDuplicates();
  for (const QString& subject : std::as_const(succeeded)) {
    if (outer != nullptr) {
      outer->append(subject);
    } else {
      resolveMessages(subject);
    }
  }
  logVolumeChanges(*this, before);
  refreshScene();
  return true;
}

bool MainWindow::canChangeModel(bool visibilityOnly) const {
  if (!visibilityOnly && keepsNoChange()) {
    return false; // mitcad#89, Play (mitcad#5279); what shows changes in the window's own state
  }
  // A download or a dropped file beside an open inspection (mitcad#2281,
  // bringInBeside) changes the design while its panel stays open.
  return m_mode == Mode::Idle || (visibilityOnly && m_mode == Mode::Sketch) || m_insertingBeside;
}

QString MainWindow::changeBlockedReason() const {
  if (keepsNoChange() && !keepsNoChangeReason().isEmpty()) {
    return keepsNoChangeReason(); // read-only, or Play (mitcad#5279)
  }
  if (m_mode == Mode::PickPlane) {
    const QString curve = sketchCurveName(); // of the 3D Curves menus (mitcad#7918)
    return curve.isEmpty() ? tr("Create Sketch is waiting for a plane: pick one or press Esc.")
                           : tr("%1 is waiting for a plane: pick one or press Esc.").arg(curve);
  }
  return tr("Finish the command or the sketch first.");
}

void MainWindow::showStatus(const QString& message, NoticeLevel level) {
  showFeatureStatus(message, level, QString());
}

void MainWindow::showFeatureStatus(const QString& given, NoticeLevel level, const QString& feature) {
  // What raised it, when it lasts only while that is open (mitcad#1621):
  // showSourceError's, or the open command panel's for an error of no
  // feature (a refused OK); it goes when that closes (closeMessageSource).
  QString source = std::exchange(m_nextStatusSource, QString());
  // The places it names itself (mitcad#3273, showPlacedStatus), taken by
  // this message only; a message about a feature paints its feature's
  // notices instead.
  QJsonArray places = std::exchange(m_nextStatusPlaces, QJsonArray());
  if (!feature.isEmpty()) {
    places = QJsonArray();
  }
  // What its row in the history opens (mitcad#4397, showDetailedStatus).
  const MessageDetails details = std::exchange(m_nextStatusDetails, MessageDetails());
  // The files it is about (mitcad#7827, showFileStatus).
  QStringList files = std::exchange(m_nextStatusFiles, QStringList());
  // A sketch's notice (mitcad#4535, showNotice): the band shows it also
  // while hints are kept out of it.
  const bool notice = std::exchange(m_nextStatusNotice, false);
  // What stands before it (mitcad#7409, runModelCommandsTelling).
  const QString before = std::exchange(m_nextStatusLead, QString());
  // What an error is about, which a later success puts right (mitcad#2181):
  // a failed feature's, or the refusal of the parameter command that runs
  // (runParameterCommand: its refusal is m_lastError; a feature that fails
  // in a change it made is the feature's), or the refusal of another model
  // command (mitcad#3715: runCommand's m_lastErrorSubject, the command and
  // its target), each only the first that applies.
  // A refusal is the last error also as the interface language shows it
  // (mitcad#5381: the drawing workspace shows modelMessage of it, which
  // without the subject would replace the refusal's entry with one that
  // nothing puts right). An error about a command that was not sent has
  // its command's subject (showSubjectStatus).
  const QString ownSubject = std::exchange(m_nextStatusOwnSubject, QString());
  const bool isLastError = given == m_lastError || (!m_lastError.isEmpty() && given == modelMessage(m_lastError));
  QString subject;
  if (level == NoticeLevel::Error && !given.isEmpty()) {
    if (!feature.isEmpty()) {
      subject = QStringLiteral("feature/") + feature;
    } else if (!ownSubject.isEmpty()) {
      subject = ownSubject;
    } else if (!m_nextStatusSubject.isEmpty() && isLastError) {
      subject = m_nextStatusSubject;
    } else if (!m_lastErrorSubject.isEmpty() && isLastError) {
      subject = m_lastErrorSubject;
    }
  }
  if (!m_statusActionLabel.isEmpty()) {
    // A message with a button has the source it was given, at any level
    // (mitcad#2090: a sketch tool's warning with Replace goes with the
    // tool), and none otherwise.
    if (given.isEmpty()) {
      source.clear();
    }
  } else {
    if (source.isEmpty() && level == NoticeLevel::Error && feature.isEmpty() && m_session != nullptr) {
      source = QStringLiteral("command");
    }
    if (given.isEmpty() || level != NoticeLevel::Error) {
      source.clear();
    }
  }
  // An edit refused on a linked component says where to change it, with
  // Open Linked Design (mitcad#1416, files/MainWindowLinks.cpp).
  if (level == NoticeLevel::Error && m_statusActionLabel.isEmpty() && showLinkedRefusal(given, before)) {
    return;
  }
  // An edit refused in a Community publication opened read-only offers
  // Copy to My Projects (mitcad#2978, cloud/MainWindowCommunityOpen.cpp).
  if (level == NoticeLevel::Error && m_statusActionLabel.isEmpty() && showCommunityRefusal(given)) {
    return;
  }
  // The model's messages in the interface language (mitcad#1284): the
  // status line, the message band, its history and the log line of the UI
  // tests show the same text. A model command's refusal has its CNC lengths
  // in the design's unit (mitcad#6503: V-Carve's Tolerance at Finish).
  const bool refused = level == NoticeLevel::Error && isLastError && !given.isEmpty();
  if (refused && files.isEmpty()) {
    files = m_commandFiles;
  }
  const QString told = refused ? cam::camMessage(given, lengthUnit()) : modelMessage(given);
  const QString message = before.isEmpty() || told.isEmpty() ? told : before + QLatin1Char(' ') + told;
  // A message whose button waits for an answer (mitcad#1416) stays in the
  // Docked status line, as in the band: a hint or a cleared status goes to
  // the history only, a progress line with Cancel of its own (mitcad#6426)
  // too. That one gives way to the next progress line, as in the band
  // (MessageLog::add).
  const bool progressed = m_statusLevel == NoticeLevel::Progress && level == NoticeLevel::Progress;
  const bool waits = level == NoticeLevel::Progress || (level == NoticeLevel::Hint && m_statusActionLabel.isEmpty());
  if (m_statusButtonRun && !progressed && waits) {
    // Its button is not the next message's.
    const QString heldAction = std::exchange(m_statusActionLabel, QString());
    const QString heldTooltip = std::exchange(m_statusActionTooltip, QString());
    std::function<void()> heldRun = std::exchange(m_statusActionRun, nullptr);
    MessageButton heldLead = std::exchange(m_statusLead, MessageButton());
    if (m_messages != nullptr) {
      if (heldAction.isEmpty()) {
        m_messages->post(message, level, feature, QString(), QString(), places, MessageDetails(), notice, false,
                         files);
      } else {
        m_messages->postAction(message, level, heldAction, std::move(heldRun), source, heldTooltip,
                               std::move(heldLead));
      }
    }
    return;
  }
  // One presentation per level (mitcad#1040, docs/ui-conventions.md
  // "Messages and severity"): the level's colour role and icon beside the
  // text, and the same level in the message band (Floating and AppKit,
  // mitcad#1042, mitcad#1098) and its history.
  m_statusIsHint = level == NoticeLevel::Hint || level == NoticeLevel::Progress;
  m_statusLevel = level;
  m_statusSource = source;   // mitcad#1621
  m_statusSubject = subject; // mitcad#2181
  m_statusFeature = feature; // its notice places on hover (mitcad#1327)
  m_statusPlaces = places;   // or its own (mitcad#3273)
  updateStatusNoticeHover(); // shown under the pointer: its own (mitcad#1609)
  if (level == NoticeLevel::Error) {
    setErrorStyleSheet(m_statusLabel);
  } else if (level == NoticeLevel::Warning) {
    setWarningStyleSheet(m_statusLabel);
  } else {
    setErrorStyleSheet(m_statusLabel, QString());
  }
  m_statusLabel->setText(message);
  const QIcon icon = noticeIcon(level);
  if (m_statusIcon == nullptr) {
    // (Not made yet: a message while the window is built.)
  } else if (icon.isNull() || message.isEmpty()) {
    m_statusIcon->clear();
    m_statusIcon->hide();
  } else {
    const int side = m_statusLabel->fontMetrics().height();
    m_statusIcon->setPixmap(icon.pixmap(QSize(side, side), devicePixelRatioF()));
    m_statusIcon->setToolTip(noticeLevelWord(level));
    m_statusIcon->setVisible(m_statusLabel->isVisibleTo(this));
  }
  // A message with a button (showActionStatus, mitcad#1416): in the
  // Floating band, and in the Docked status bar beside the message; any
  // other message takes the status bar's button away.
  const QString actionLabel = std::exchange(m_statusActionLabel, QString());
  const QString actionTooltip = std::exchange(m_statusActionTooltip, QString());
  std::function<void()> actionRun = std::exchange(m_statusActionRun, nullptr);
  // And its second button, before it (mitcad#3617).
  MessageButton lead = std::exchange(m_statusLead, MessageButton());
  if (m_statusActionButton != nullptr) {
    const bool shown = !actionLabel.isEmpty() && !message.isEmpty() && actionRun;
    m_statusButtonRun = shown ? actionRun : std::function<void()>();
    m_statusActionButton->setText(shown ? actionLabel : QString());
    m_statusActionButton->setToolTip(shown ? actionTooltip : QString());
    m_statusActionButton->setAccessibleName(shown ? actionLabel : QString());
    m_statusActionButton->setVisible(shown);
    if (m_statusLeadButton != nullptr) {
      const bool leadShown = shown && !lead.label.isEmpty() && lead.run;
      m_statusLeadRun = leadShown ? lead.run : std::function<void()>();
      m_statusLeadButton->setText(leadShown ? lead.label : QString());
      m_statusLeadButton->setToolTip(leadShown ? lead.tooltip : QString());
      m_statusLeadButton->setAccessibleName(leadShown ? lead.label : QString());
      m_statusLeadButton->setVisible(leadShown);
    }
    // Its place once the status bar is laid out (also when only its label
    // changed).
    TestSync::singleShot(0, this, [this] { logStatusActionPlace(); });
  }
  if (m_messages != nullptr) {
    if (!actionLabel.isEmpty()) {
      m_messages->postAction(message, level, actionLabel, std::move(actionRun), source, actionTooltip,
                             std::move(lead));
    } else {
      // An action refused by the edit guard (mitcad#4510): listed in the
      // warning history, and shown beside the pointer as a warning is.
      const bool refusal = isActionRefusal(given, level);
      m_messages->post(message, level, feature, source, subject, places, details, notice, refusal, files);
      presentAtPointer(message, level, refusal);
    }
  }
  if (!subject.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Status error about %1").arg(subject);
  }
  if (!source.isEmpty()) {
    // Raised now: its source closing in the same turn (a tool that ends on
    // its own failure) leaves it, as it says why (closeMessageSource).
    m_freshSourceError = source;
    QTimer::singleShot(0, this, [this] { m_freshSourceError.clear(); });
    qDebug().noquote() << QStringLiteral("Status error source: %1").arg(source);
  }
  if (!message.isEmpty() && !m_statusIsHint) {
    // The level as the UI tests read it (mitcad#1040); hints are many.
    qDebug().noquote() << statusLogLine(level, message);
  }
  if (isProblem(level)) {
    qWarning().noquote() << logname::text(message);
  }
  // A crash in the geometry kernel is an internal error (mitcad#62).
  if (level == NoticeLevel::Error && m_reports != nullptr) {
    m_reports->errorShown(message);
  }
}

void MainWindow::clearDesignMessages() {
  m_exportFolderUnsaved.clear(); // the design before had no file (mitcad#7241)
  // Another design in the window (New, Open, Open Recent, a file from the
  // system, recovery, an import into a new design; mitcad#1174): the
  // previous design's message goes, an error too, from the Docked status
  // line and from the message band (its stub as well); the history keeps
  // it.
  clearStatusLine();
  qDebug().noquote() << QStringLiteral("Status line cleared (another design)");
  if (m_messages != nullptr) {
    m_messages->clear("another design");
  }
  // The section warning went with it (mitcad#1230): the new design's
  // sections report their own.
  m_sectionReport = SectionReport{};
  // And Cancel Sketch's Redo with its message (mitcad#4622).
  m_canceledSketchRedo = CanceledSketchRedo();
  // And the warning after a drag (mitcad#6028).
  m_dragWarning.reset();
}

void MainWindow::clearStatusLine() {
  m_statusIsHint = true;
  m_statusLevel = NoticeLevel::Hint;
  m_statusSource.clear();  // mitcad#1621
  m_statusSubject.clear(); // mitcad#2181
  // Its feature's places with it (mitcad#1609), and its own (mitcad#3273).
  m_statusFeature.clear();
  m_statusPlaces = QJsonArray();
  updateStatusNoticeHover();
  if (m_statusLabel != nullptr) {
    setErrorStyleSheet(m_statusLabel, QString());
    m_statusLabel->clear();
  }
  if (m_statusIcon != nullptr) {
    m_statusIcon->clear();
    m_statusIcon->hide();
  }
  // The message's button with it (mitcad#1416), its second one too
  // (mitcad#3617).
  hideStatusActionButtons();
}

void MainWindow::hideStatusActionButtons() {
  m_statusButtonRun = nullptr;
  m_statusLeadRun = nullptr;
  if (m_statusActionButton != nullptr) {
    m_statusActionButton->hide();
  }
  if (m_statusLeadButton != nullptr) {
    m_statusLeadButton->hide();
  }
  // Hidden, their places are no longer the ones logged: a button shown
  // again at the same place is logged again, as the Floating band's are
  // (mitcad#4622: Cancel Sketch's Redo withdrawn, then offered again).
  m_loggedStatusAction.clear();
  m_loggedStatusLead.clear();
}

void MainWindow::resolveMessages(const QString& subject) {
  // The cause of a shown error was put right (mitcad#2181,
  // docs/ui-conventions.md "The message band"): the band does not keep
  // it, in full or as its stub, nor does the Docked status line.
  if (m_messages != nullptr) {
    m_messages->resolve(subject);
  }
  if (m_statusLevel == NoticeLevel::Error && MessageLog::sourceCovers(subject, m_statusSubject)) {
    qDebug().noquote() << QStringLiteral("Status line cleared (put right): %1").arg(m_statusSubject);
    clearStatusLine();
  }
}

void MainWindow::resolveCommand(const QJsonObject& command) {
  for (const QString& subject : MessageLog::subjectsPutRight(command)) {
    if (m_heldResolves != nullptr) {
      m_heldResolves->append(subject);
    } else {
      resolveMessages(subject);
    }
  }
}

void MainWindow::resolveFixedFeatureErrors() {
  // The error shown about a failed feature, in the band or the Docked
  // status line, goes when the feature computes now (an undo, a
  // parameter or an edit that put it right).
  QStringList subjects;
  if (m_messages != nullptr) {
    if (const MessageEntry* shown = m_messages->log().shownError(QStringLiteral("feature"))) {
      subjects << shown->subject;
    }
  }
  if (m_statusLevel == NoticeLevel::Error && MessageLog::sourceCovers(QStringLiteral("feature"), m_statusSubject) &&
      !subjects.contains(m_statusSubject)) {
    subjects << m_statusSubject;
  }
  for (const QString& subject : subjects) {
    const DocumentSnapshot::Feature* feature = m_snapshot.feature(subject.mid(QStringLiteral("feature/").size()));
    if (feature != nullptr && (feature->status == QStringLiteral("ok") || feature->status == QStringLiteral("warning"))) {
      qDebug().noquote() << QStringLiteral("Feature %1 computes again: its error is put right").arg(feature->name);
      resolveMessages(subject);
    }
  }
}

void MainWindow::createSketchOn(const SelectionItem& plane) {
  if (m_mode == Mode::Idle && isSketchSupport(plane, false) &&
      !refuseReadOnly(QStringLiteral("sketch.create")) && offerAssemblyModeling(QStringLiteral("sketches"))) {
    if (!settleHeldParameters() || !leaveDrawing()) { // mitcad#6708, mitcad#707
      return;
    }
    setSketchKind(false); // the browser's Create Sketch makes a 2D one (mitcad#1524)
    // The design policy (mitcad#220): of the active component, and of the
    // plane's owner.
    QString refused = refreshSketchSupports();
    if (refused.isEmpty()) {
      refused = sketchSupportRefusal(plane);
    }
    if (!refused.isEmpty()) {
      showError(tr("Create Sketch: %1").arg(refused));
      qInfo().noquote() << QStringLiteral("Create Sketch refused: %1").arg(logname::text(refused));
      return;
    }
    createSketchOnPick(plane);
  }
}

void MainWindow::pickItems(const Selection& items) {
  if (pickAfterOk(0)) {
    m_controller->showSelection({});
    return;
  }
  if (m_session) {
    // A row picked in the browser goes to the command's active input, as
    // a click in the view would.
    for (const SelectionItem& item : m_session->wholeThingsOnce(items)) {
      m_session->picked({item}, Qt::NoModifier, false);
    }
    m_controller->showSelection({});
    return;
  }
  if (m_mode == Mode::PickPlane) {
    for (const SelectionItem& item : items) {
      if (isSketchSupport(item, m_sketchSpatial)) {
        qDebug().noquote() << QStringLiteral("Create Sketch picked %1").arg(summarize({item}));
        // A browser row of geometry the design policy leaves out.
        if (const QString refused = sketchSupportRefusal(item); !refused.isEmpty()) {
          showError(tr("Create Sketch: %1").arg(refused));
          qInfo().noquote() << QStringLiteral("Create Sketch refused: %1").arg(logname::text(refused));
          return;
        }
        createSketchOnPick(item);
        return;
      }
    }
    return;
  }
  // Features without faces at the marker (rolled back, consumed, suppressed)
  // are left out; a curve feature stays while its curve is there
  // (mitcad#3074).
  Selection kept;
  for (const SelectionItem& item : items) {
    if (item.kind != SelectKind::Feature || keepSelected(item)) {
      kept.append(item);
    }
  }
  setSelection(kept);
}

void MainWindow::lookAt(const SelectionItem& item) {
  try {
    gp_Dir normal;
    gp_Dir up;
    // Shown as a new sketch on it opens, whatever the view was before
    // (mitcad#6565); else with an up of its own.
    bool upright = false;
    if (item.kind == SelectKind::Plane) {
      const QJsonObject datum = queryObject(
          {{QStringLiteral("query"), QStringLiteral("datum")}, {QStringLiteral("uid"), item.owner}});
      normal = gp_Dir(vectorOf(datum.value(QStringLiteral("normal"))));
      up = gp_Dir(vectorOf(datum.value(QStringLiteral("y_axis"))));
      // A coordinate system and a joint origin say their own X and Y, which
      // a sketch on them keeps too.
      const DocumentSnapshot::Feature* feature = m_snapshot.feature(item.owner);
      upright = feature == nullptr || (feature->type != QStringLiteral("coordinate_system") &&
                                       feature->type != QStringLiteral("joint_origin"));
    } else if (item.kind == SelectKind::Face) {
      // A planar face from outside the body.
      SelectionItem own = item;
      own.occurrence.clear();
      const TopoDS_Shape shape = itemShape(own);
      TopExp_Explorer faces(shape, TopAbs_FACE);
      if (!faces.More()) {
        return;
      }
      const TopoDS_Face& face = TopoDS::Face(faces.Current());
      // A flat spline face too (a sheet body's wall, mitcad#1554); the
      // normal outward.
      const std::optional<gp_Pln> planar = geometry::face_plane(face);
      if (!planar) {
        return;
      }
      normal = planar->Axis().Direction();
      upright = true;
    } else if (item.kind == SelectKind::Sketch || item.kind == SelectKind::Profile) {
      geometry::Frame frame;
      if (!sketchFrame(queryObject({{QStringLiteral("query"), QStringLiteral("sketch")},
                                    {QStringLiteral("uid"), item.owner}}),
                       frame)) {
        return;
      }
      const gp_Ax3 plane = toAx3(frame);
      normal = plane.Direction();
      up = plane.YDirection();
    } else {
      return;
    }
    if (!item.occurrence.isEmpty()) {
      const gp_Trsf placement = placementOf(item.occurrence).Transformation();
      normal.Transform(placement);
      up.Transform(placement);
    }
    if (upright) {
      // The model's rule, on the plane where its occurrence places it.
      const std::string plane = item.kind == SelectKind::Plane ? item.owner.toStdString() : std::string();
      const mitcad::UprightView shown = mitcad::upright_view(plane, normal.X(), normal.Y(), normal.Z());
      normal = gp_Dir(shown.normal[0], shown.normal[1], shown.normal[2]);
      up = gp_Dir(shown.up[0], shown.up[1], shown.up[2]);
    }
    m_viewer->lookAlong(normal, up);
    qDebug().noquote() << QStringLiteral("Look at %1").arg(item.logDescription());
  } catch (const std::exception& e) {
    showError(errorText(e));
  }
}

void MainWindow::showNamedView(const QString& view) {
  if (view.startsWith(QStringLiteral("named:"))) {
    const QString name = view.mid(6);
    for (const QJsonValue& value : std::as_const(m_snapshot.namedViews)) {
      if (value.toObject().value(QStringLiteral("name")).toString() == name) {
        m_viewer->setCamera(ViewController::cameraOf(value.toObject()));
        qDebug().noquote() << QStringLiteral("View %1").arg(name);
        // The Display State it brings (mitcad#5530): one undo step, while
        // the design may change; else the camera alone. (Copied first: the
        // command refreshes the snapshot this loop reads.)
        const QString state = value.toObject().value(QStringLiteral("display_state")).toString();
        if (state.isEmpty()) {
          return;
        }
        if (m_mode == Mode::Idle && canChangeModel() &&
            runModelCommand({{QStringLiteral("cmd"), QStringLiteral("apply_display_state")},
                             {QStringLiteral("name"), state}})) {
          qDebug().noquote() << QStringLiteral("Display state applied: %1").arg(state);
        }
        return;
      }
    }
    return;
  }
  if (view == QStringLiteral("home")) {
    m_viewer->goHome();
    qDebug().noquote() << "View home";
    return;
  }
  m_viewController->showStandardView(view);
}

void MainWindow::fitView() {
  if (drawingOpen()) {
    m_drawingWorkspace->fitSheet();
    return;
  }
  // The selection, outside commands and sketches (whose picks are inputs).
  if (m_mode == Mode::Idle && !m_selection.isEmpty()) {
    std::vector<gp_Pnt> corners;
    mcpItemCorners(m_selection, corners, nullptr);
    if (!corners.empty()) {
      Bnd_Box box;
      for (const gp_Pnt& corner : corners) {
        box.Add(corner);
      }
      m_viewer->frameBox(box);
      qDebug().noquote() << QStringLiteral("Fit: the selection");
      return;
    }
  }
  // Isolated bodies: those, not the origin and what else is shown.
  if (!m_isolation.isEmpty()) {
    const Bnd_Box box = m_viewer->bodiesBox();
    if (!box.IsVoid()) {
      m_viewer->frameBox(box);
      qDebug().noquote() << QStringLiteral("Fit: the isolated bodies");
      return;
    }
  }
  m_viewer->fitAll();
  qDebug().noquote() << QStringLiteral("Fit: everything shown");
}

Bnd_Box MainWindow::itemsBox(const Selection& items) const {
  Bnd_Box box;
  Selection shaped;
  for (const SelectionItem& item : items) {
    if (item.kind == SelectKind::Component && item.occurrence.isEmpty()) {
      box.Add(m_viewer->bodiesBox()); // the root component: the bodies shown
    } else {
      shaped.append(item);
    }
  }
  std::vector<gp_Pnt> corners;
  mcpItemCorners(shaped, corners, nullptr);
  for (const gp_Pnt& corner : corners) {
    box.Add(corner);
  }
  return box;
}

bool MainWindow::canFrameItems(const Selection& items) const { return !drawingOpen() && !itemsBox(items).IsVoid(); }

bool MainWindow::frameItems(const Selection& items) {
  if (drawingOpen()) {
    return false;
  }
  const Bnd_Box box = itemsBox(items);
  if (box.IsVoid()) {
    return false;
  }
  m_viewer->frameBox(box);
  return true;
}

void MainWindow::saveNamedView(const QString& name, bool replace) {
  m_viewController->saveNamedView(name, replace);
}

void MainWindow::editNamedView(const QString& name) {
  if (m_mode != Mode::Idle || !canChangeModel()) {
    return;
  }
  const CommandDef* def = m_registry->find(editNamedViewCommandId());
  if (def == nullptr) {
    return;
  }
  for (const QJsonValue& value : std::as_const(m_snapshot.namedViews)) {
    if (value.toObject().value(QStringLiteral("name")).toString() == name) {
      startFeatureCommand(*def, QString(), value.toObject());
      return;
    }
  }
}

void MainWindow::lookAtSelection() {
  if (m_mode == Mode::Sketch) {
    m_sketch->lookAt();
    qDebug().noquote() << QStringLiteral("Look at sketch %1").arg(m_sketch->uid());
    return;
  }
  const Selection selection = m_selection; // lookAt's reads may wait (mitcad#7748)
  for (const SelectionItem& item : selection) {
    if (item.kind == SelectKind::Plane || item.kind == SelectKind::Sketch ||
        item.kind == SelectKind::Profile || isSketchPlane(item)) {
      lookAt(item);
      return;
    }
  }
  showHint(tr("Look At: select a plane, a planar face or a sketch first."));
}

// The Origin folder's light bulb is saved in the document (P9): a model
// command, an undo step that recomputes nothing; refreshScene shows what the
// document then says. Isolate is too, run as the light bulbs are
// (BrowserController::isolateItems, mitcad#2769).
void MainWindow::setOriginShown(bool shown) {
  if (!canChangeModel(true)) {
    return;
  }
  runModelCommand({{QStringLiteral("cmd"), QStringLiteral("set_origin_visible")}, {QStringLiteral("visible"), shown}});
}

void MainWindow::showHint(const QString& message) { showStatus(message, NoticeLevel::Hint); }

void MainWindow::showPlacedStatus(const QString& message, NoticeLevel level, const QJsonArray& places) {
  m_nextStatusPlaces = places; // showFeatureStatus takes it
  showStatus(message, level);
}

void MainWindow::showDetailedStatus(const QString& message, NoticeLevel level, const MessageDetails& details) {
  m_nextStatusDetails = details; // showFeatureStatus takes it
  showStatus(message, level);
}

void MainWindow::showFileStatus(const QString& message, NoticeLevel level, const QStringList& files,
                                const QJsonArray& places) {
  m_nextStatusFiles = files; // showFeatureStatus takes it
  showPlacedStatus(message, level, places);
}

void MainWindow::showSubjectStatus(const QString& message, NoticeLevel level, const QString& subject) {
  m_nextStatusOwnSubject = subject; // showFeatureStatus takes it
  showStatus(message, level);
}

void MainWindow::showWarning(const QString& message) {
  // A warning, not an error (mitcad#655: 3D Print's export warnings), and
  // a warning on every surface (mitcad#1040).
  showStatus(message, NoticeLevel::Warning);
}

void MainWindow::showError(const QString& message) { showStatus(message, NoticeLevel::Error); }

void MainWindow::showNotice(const QString& message, NoticeLevel level) {
  m_nextStatusNotice = !message.isEmpty(); // showFeatureStatus takes it
  showStatus(message, level);
}

void MainWindow::showSourceError(const QString& message, const QString& source) {
  m_nextStatusSource = source; // showFeatureStatus takes it
  showStatus(message, NoticeLevel::Error);
}

void MainWindow::showSourceAction(const QString& message, NoticeLevel level, const QString& source,
                                  const QString& action, const QString& tooltip, std::function<void()> run) {
  // A sketch tool's refusal with Replace (mitcad#2090): the message and
  // its button go when the tool, its next pick or Esc closes the source.
  showActionStatus(message, level, action, std::move(run), source, tooltip);
}

void MainWindow::closeMessageSource(const QString& source) {
  // An error of a tool, a value editor, a sketch or a command panel goes
  // when that closes (mitcad#1621): from the Docked status line and from
  // the message band (its stub, `cleared`); the history keeps it. Not one
  // raised in this same turn: the source closed on its own failure, and the
  // error says why.
  if (MessageLog::sourceCovers(source, m_freshSourceError)) {
    qDebug().noquote() << QStringLiteral("Message source closed: %1 (its error raised just now stays)").arg(source);
    return;
  }
  if (m_statusLabel != nullptr && !m_statusLabel->text().isEmpty() &&
      MessageLog::sourceCovers(source, m_statusSource)) {
    m_statusSource.clear();
    m_statusIsHint = true;
    m_statusLevel = NoticeLevel::Hint;
    m_statusFeature.clear();
    m_statusPlaces = QJsonArray(); // mitcad#3273
    updateStatusNoticeHover();
    setErrorStyleSheet(m_statusLabel, QString());
    m_statusLabel->clear();
    if (m_statusIcon != nullptr) {
      m_statusIcon->clear();
      m_statusIcon->hide();
    }
    // Its button with it (mitcad#2090), its second one too (mitcad#3617).
    hideStatusActionButtons();
    qDebug().noquote() << QStringLiteral("Status line cleared (%1 closed)").arg(source);
  }
  if (m_messages != nullptr) {
    m_messages->closeSource(source);
  }
}

// ---------------------------------------------------------------------------
// Selection outside commands

SelectFilter MainWindow::idleFilter() const {
  SelectFilter filter;
  for (auto it = m_filterActions.cbegin(); it != m_filterActions.cend(); ++it) {
    if (it.value()->isChecked()) {
      filter |= SelectFilter::fromInt(it.key());
    }
  }
  return filter;
}

void MainWindow::pick(const Selection& items, Qt::KeyboardModifiers modifiers) {
  if (!pickAfterOk(0)) {
    onPicked(items, modifiers, false);
  }
}

quint64 MainWindow::settleClicks() {
  m_viewer->applyPendingPicks(QStringLiteral("OK"));
  return m_viewer->lastClick();
}

bool MainWindow::picksWaiting() const {
  return m_picksWaiting > 0 || m_viewer->keepsClicks();
}

void MainWindow::pickTaken() {
  --m_picksWaiting;
  if (m_picksWaiting == 0 && m_session) {
    m_session->picksTaken();
  }
}

bool MainWindow::pickAfterOk(quint64 click) const {
  if (!m_session || !m_session->commitCameBefore(click)) {
    return false;
  }
  qDebug().noquote() << QStringLiteral("Pick not taken: %1's OK came before it").arg(m_session->def().name);
  return true;
}

// The view's picks reach onPicked by a queued connection (above in the
// constructor): the ones emitted already are delivered now.
void MainWindow::deliverPendingPicks() {
  QCoreApplication::sendPostedEvents(this, QEvent::MetaCall);
}

void MainWindow::onPicked(const Selection& items, Qt::KeyboardModifiers modifiers, bool window, quint64 click) {
  // A click before this one may have confirmed the command meanwhile (a
  // pick without a number says so when it is made).
  if (click != 0 && pickAfterOk(click)) {
    return;
  }
  if (m_nativeUi && m_session) {
    // The session invalidates an in-flight preview before queuing picks.
    m_session->picked(items, modifiers, window, click);
    return;
  }
  if (modelBusy()) {
    // A pick queued before a job began: it takes effect after the job,
    // unless Esc cleared the selection meanwhile (dropPendingPicks). The
    // wait goes on a UI test's slow step (mitcad#5772).
    if (m_session) {
      m_session->pickWaits();
    }
    const quint64 escaped = m_escapedPicks;
    QElapsedTimer waited;
    waited.start();
    ++m_picksWaiting; // OK pressed meanwhile waits for it (mitcad#7012)
    whenIdle(this, [this, items, modifiers, window, click, escaped, waited] {
      const auto taken = qScopeGuard([this] { pickTaken(); });
      StepTimings::add(QStringLiteral("pick waited for the model"), waited.elapsed());
      if (escaped != m_escapedPicks) {
        qDebug().noquote() << QStringLiteral("Pick while the model computed: dropped, Esc cleared the selection");
        return;
      }
      onPicked(items, modifiers, window, click);
    });
    return;
  }
  if (m_session) {
    m_session->picked(items, modifiers, window, click);
    return;
  }
  // An annotation's pick or plane picked again (its editor's Pick Again…).
  if (m_annotationPick && m_mode == Mode::Idle) {
    if (window) {
      m_viewer->windowSelectionApplied();
    }
    annotationPicked(window ? Selection() : items);
    return;
  }
  // The Render workspace's Paint and Pick Up (mitcad#2013): a click is
  // theirs and selects nothing.
  if (m_renderWorkspace != nullptr && m_mode == Mode::Idle && !window && m_renderWorkspace->takePick(items)) {
    return;
  }
  if (m_mode == Mode::PickPlane) {
    qDebug().noquote() << QStringLiteral("Create Sketch picked %1").arg(summarize(items));
    for (const SelectionItem& item : items) {
      // The view's filter already leaves out what the design policy
      // refuses; a pick queued before it changed is checked again.
      if (isSketchSupport(item, m_sketchSpatial) && sketchSupportRefusal(item).isEmpty()) {
        // The planes lie behind the model (mitcad#844): one is not picked
        // through a face in front of it that the pick refuses (the filter
        // leaves that face out); the face says why instead. A plane chosen
        // from the pick list is named, not hit through the face, and is
        // taken (mitcad#3340). An origin plane is drawn over the bodies
        // while the pick lasts and taken where it is drawn, whatever lies
        // in front of it (mitcad#4299).
        if (item.kind == SelectKind::Plane && !window && !m_viewer->clickNamedItem(click) &&
            !m_viewer->drawsOriginPlaneOver(item)) {
          if (const std::optional<SelectionItem> front = m_viewer->untestedClickItem();
              front && front->kind == SelectKind::Face) {
            refusePlanePick(*front);
            return;
          }
        }
        createSketchOnPick(item);
        return;
      }
    }
    // Nothing that takes the sketch: what was clicked says why
    // (mitcad#474), a face that is not planar or one the design policy
    // leaves out, which the view's filter does not pick.
    if (!items.isEmpty()) {
      refusePlanePick(items.first());
    } else if (const std::optional<SelectionItem> refused = window ? std::nullopt : m_viewer->takeRefusedClick()) {
      refusePlanePick(*refused);
    }
    return;
  }
  if (m_mode == Mode::Sketch && m_sketch->tool() != nullptr) {
    return;
  }
  // A double-click on a face, edge, vertex or body opens the edit of the
  // feature that made it (mitcad#4143), a Flex item its edit session (owner
  // 14.11.2026); its first click selected it, the second changes nothing.
  if (m_mode == Mode::Idle && !window && featureDoubleClicked(items, modifiers, click)) {
    return;
  }
  // A click selects, Ctrl or Shift adds or removes; a window
  // selects what it holds of one kind. In sketch mode (mitcad#217) Shift
  // also widens a click to the filter's empty rows, and adds or removes as
  // Ctrl does (mitcad#3607); a window there keeps every kind the filter let
  // it take.
  const bool sketching = m_mode == Mode::Sketch;
  // Click adds to the selection in sketches (mitcad#1403): a click with no
  // tool running adds or removes as Ctrl+click does, and one on empty space
  // clears (Ctrl+click or Shift+click on empty space keeps the selection).
  // Click adds to the selection in the 3D view (mitcad#3242) does the same
  // outside sketch mode, where Ctrl and Shift still add; a window and the
  // command panels (m_session, above) keep their own rules.
  ClickSelectionRule rule;
  rule.sketching = sketching;
  rule.window = window;
  rule.clickAdds = !window && (sketching ? sketch::clickAddsToSelection() : viewClickAddsToSelection());
  // Shift with Alt names the component to pick and does not add (mitcad#8142).
  const bool add = clickKeepsSelection(rule, !items.isEmpty(),
                                       sketching ? modifiers : wholePickSelectionKeys(modifiers));
  Selection next = add ? m_selection : Selection();
  // A click on empty space takes an annotation's highlight away too, also
  // when the view's own selection was empty already and setSelection sees
  // no change (mitcad#6042); so does one on what is selected already, whose
  // Delete is then the geometry's (mitcad#6677). A click on an annotation
  // never comes here (its overlay takes it).
  if (!items.isEmpty() || !add) {
    dropAnnotationHighlight();
  }
  // A pick that leaves nothing selected clears the timeline's selection too,
  // as Esc does (mitcad#7409): its frames stayed, and its menu and Delete
  // took features that nothing showed as selected any more. A Ctrl+click on
  // empty space keeps both.
  const auto apply = [this, &next, keeps = add && items.isEmpty()] {
    if (next.isEmpty() && !keeps && m_mode == Mode::Idle) {
      m_controller->timeline()->setSelectedFeatures({});
      if (m_animation) {
        m_animation->selection.clear(); // a click in the view stops no Animate Joint
      }
    }
    setSelection(next);
  };
  if (window) {
    // The main window's part of a window selection (mitcad#670): the
    // sketch's annotations in it, and the selection set and highlighted.
    ScopedTiming timing("window selection");
    const Selection taken = sketching ? sketchWindowItems(items) : items;
    const SelectKind kind = sketching ? SelectKind::None : preferredKind(items);
    // By a set: a window over a large design takes thousands (mitcad#1631).
    QSet<SelectionItem> kept(next.cbegin(), next.cend());
    for (const SelectionItem& item : taken) {
      if ((sketching || item.kind == kind) && !kept.contains(item)) {
        kept.insert(item);
        next.append(item);
      }
    }
    timing.setDetail(QStringLiteral("%1 item(s)").arg(next.size()));
    apply();
    timing.finish();
    m_viewer->windowSelectionApplied();
    return;
  }
  if (!items.isEmpty()) {
    const SelectionItem& item = items.first();
    // A block's instance is picked as one (mitcad#2110).
    const Selection whole = sketching ? m_sketch->instanceSelection(item) : Selection();
    if (add && next.contains(item)) {
      next.removeAll(item);
      for (const SelectionItem& member : whole) {
        next.removeAll(member);
      }
    } else if (!next.contains(item)) {
      next.append(item);
      for (const SelectionItem& member : whole) {
        if (!next.contains(member)) {
          next.append(member);
        }
      }
    }
  }
  apply();
}

void MainWindow::setSelection(const Selection& items) {
  // BrowserController queues widget signals, then calls pickItems synchronously.
  // Read the feature context in that host call, rather than racing the queued
  // selection with a separate direct timeline signal connection.
  m_timelineSelection = m_controller ? m_controller->pickingFeatures() : QStringList();
  const bool changed = items != m_selection;
  m_selection = items;
  // Select Child's way back ends with any selection but the step's own
  // (mitcad#5212).
  m_selectionSteps.selectionChanged(items);
  if (changed) {
    // A selection of the view's own takes an annotation's highlight
    // away (the Annotations window highlights through
    // highlightAnnotations, not here).
    dropAnnotationHighlight();
    clearCardReads(); // m_idleMeasurements, and a batch still reading (mitcad#4944)
    m_activity->work(); // a selection keeps the edit lock active (mitcad#89)
    // The first items by name: a whole large design selected (mitcad#1631)
    // would write tens of thousands.
    constexpr int kLoggedNames = 100;
    QStringList names;
    for (const SelectionItem& item : items.mid(0, kLoggedNames)) {
      names << item.logDescription();
    }
    if (items.size() > kLoggedNames) {
      names << QStringLiteral("and %1 more").arg(items.size() - kLoggedNames);
    }
    qDebug().noquote() << QStringLiteral("Selected: %1%2").arg(
        summarize(items),
        names.isEmpty() ? QString() : QStringLiteral(" [%1]").arg(names.join(QStringLiteral("; "))));
    // The Render workspace's Look shows what is picked and its appearance.
    if (m_renderWorkspace != nullptr && m_renderWorkspace->isOpen()) {
      m_renderWorkspace->selectionChanged();
    }
  }
  // Each part's time, so that a slow selection names its slow part
  // (mitcad#981): the view's highlights and the card, the sketch, the
  // browser and timeline.
  QElapsedTimer selectionClock;
  selectionClock.start();
  m_idleHighlightMs = 0;
  m_idleCardMs = 0;
  m_idleMeasureMs = 0;
  updateIdleView();
  const qint64 viewMs = selectionClock.restart();
  m_sketch->refreshView();
  if (m_sketch3d != nullptr && m_sketch3d->isActive()) {
    m_palette3d->refresh(); // the selection described (mitcad#1524)
  }
  const qint64 sketchMs = selectionClock.restart();
  m_controller->showSelection(m_selection);
#ifdef MITCAD_MACOS_NATIVE_UI
  if (m_nativeWindow) {
    // A collection pick need not change the document or refresh the whole
    // native window. Its peer collections still need the current selection.
    m_nativeWindow->setSelection(m_controller->browser()->selectedPresentationKeys());
    const QString entry = m_controller->timeline()->selectedEntry(); // mitcad#6671
    m_nativeWindow->setHistorySelection(entry.isEmpty() ? m_controller->timeline()->selectedFeatures()
                                                        : QStringList{entry});
  }
#endif
  const qint64 browserMs = selectionClock.elapsed();
  followQuickTodo();
  followNotebookSelection();
  if (changed) {
    qDebug().noquote() << QStringLiteral("Selection timing: view %1 ms (highlights %2, card %3, measure %4), "
                                         "sketch %5 ms, browser %6 ms")
                              .arg(viewMs)
                              .arg(m_idleHighlightMs)
                              .arg(m_idleCardMs)
                              .arg(m_idleMeasureMs)
                              .arg(sketchMs)
                              .arg(browserMs);
  }
}

void MainWindow::updateIdleView() {
  // An annotation's pick waited for ends when a command or a sketch starts.
  if (m_mode != Mode::Idle) {
    m_annotationPick.reset();
  }
  // The command panel's notice places go with the command (mitcad#1327).
  if (m_mode != Mode::Command && (m_noticeHoverSource == QStringLiteral("panel") ||
                                  m_noticeHoverSource == QStringLiteral("panel note"))) {
    m_noticeHoverSource.clear();
    m_noticeHover = QJsonArray();
    m_noticeHoverBodies.clear();
  }
  // Preferences › Sketch › Show Autoselect after sketching (mitcad#3797).
  m_autoselect->setActive(m_mode == Mode::Idle && sketch::showAutoselectAfterSketching());
  updateSelectionCreate();
  updateDatumHandles(); // a selected construction plane's or axis's (mitcad#1748)
  updatePlaneNormals(); // its normal, and a hovered plane's (mitcad#6564)
  updateMakeCard(); // the Make tab's body card (mitcad#1049)
  updateModeBanner();
  updateFlexEdit(); // a selected Flex item's handles (mitcad#1713)
  updateGravity();  // a hanging item goes back when a command or a sketch starts (mitcad#1713)
  followSymbolCards(); // the Symbol Library's close with their sketch (mitcad#6225)
  if (m_mode == Mode::Command) {
    return;
  }
  m_viewer->setHoverColor(hoverColor());
  m_viewer->setOpeningEdges(false); // the idle selection's only (below)
  if (m_mode == Mode::PickPlane) {
    // Faces and planes the design policy leaves out (mitcad#220) are not
    // picked or highlighted, whatever else the pick would allow.
    m_viewer->setPickFilter(SelectKind::Plane | SelectKind::Face, [this](const SelectionItem& item) {
      return isSketchSupport(item, m_sketchSpatial) && sketchSupportRefusal(item).isEmpty();
    });
    m_viewer->setHighlights({});
    return;
  }
  // A sketch tool takes the clicks; nothing is picked or highlighted. In
  // sketch mode, the sketch's selection filter decides (mitcad#217): only
  // the edited sketch's geometry, never another sketch's.
  const bool drawing = m_mode == Mode::Sketch && m_sketch->tool() != nullptr;
  if (m_mode == Mode::Sketch && m_sketch3d != nullptr && m_sketch3d->isActive() && m_sketch3d->toolActive() &&
      m_sketch3d->pickingNormal()) {
    // A Center Point Arc's Pick Normal (mitcad#1525): lines and edges,
    // datum axes and planar faces; only while its tool is on (mitcad#1835).
    m_viewer->setPickFilter(SelectKind::SketchCurve | SelectKind::Edge | SelectKind::Axis | SelectKind::Face,
                            [](const SelectionItem& item) {
                              return item.kind != SelectKind::Face || item.geometry == QStringLiteral("plane");
                            });
  } else if (m_mode == Mode::Sketch && m_sketch3d != nullptr && m_sketch3d->isActive() &&
             m_sketch3d->pickingFaceLimit()) {
    m_viewer->setPickFilter(SelectKind::Face); // a Line's Limit to Face (mitcad#8106)
  } else if (m_mode == Mode::Sketch && m_sketch3d != nullptr && m_sketch3d->isActive() &&
             m_sketch3d->pickingExtendTarget()) {
    // What Extend runs the picked end to (mitcad#6979): faces, construction
    // planes and other sketches (their planes).
    m_viewer->setPickFilter(SelectKind::Face | SelectKind::Plane | SelectKind::SketchPoint | SelectKind::SketchCurve,
                            [this](const SelectionItem& item) {
                              return item.kind == SelectKind::Face || item.kind == SelectKind::Plane ||
                                     item.owner != m_sketch3d->uid();
                            });
    if (m_pickPlacesFilter != kSketch3dExtendPlaces) {
      m_pickPlacesFilter = kSketch3dExtendPlaces;
      logPickPlaces(m_pickPlacesFilter);
    }
  } else if (m_mode == Mode::Sketch && m_sketch3d != nullptr && m_sketch3d->isActive() &&
             m_sketch3d->sourcePick() == sketch::Sketch3dController::SourcePick::Plane) {
    // The plane of a Symmetric or On Plane relation (mitcad#1661): planar
    // faces, construction planes and other sketches (their planes).
    m_viewer->setPickFilter(SelectKind::Face | SelectKind::Plane | SelectKind::SketchPoint | SelectKind::SketchCurve,
                            [this](const SelectionItem& item) {
                              if (item.kind == SelectKind::Face) {
                                return item.geometry == QStringLiteral("plane");
                              }
                              return item.kind == SelectKind::Plane || item.owner != m_sketch3d->uid();
                            });
  } else if (m_mode == Mode::Sketch && m_sketch3d != nullptr && m_sketch3d->isActive() &&
             m_sketch3d->picksSources()) {
    // A 3D sketch's drawing tool, or its Attach and Replace Reference
    // (mitcad#1526), snaps to what the view shows (mitcad#1525):
    // points and curves of sketches, body vertices, edges and faces
    // (mitcad#1549), Intersection Curves, construction points (mitcad#3999:
    // a linked point that follows one; the origin point is the sketch's own
    // Origin snap); the clicks are the tool's.
    m_viewer->setPickFilter(SelectKind::SketchPoint | SelectKind::SketchCurve | SelectKind::Vertex |
                                SelectKind::Edge | SelectKind::Face | SelectKind::Feature | SelectKind::Point,
                            [this](const SelectionItem& item) {
                              if (item.kind == SelectKind::Point) {
                                return !kOriginDatums.contains(item.owner);
                              }
                              if (item.kind != SelectKind::Feature) {
                                return true;
                              }
                              const DocumentSnapshot::Feature* feature = m_snapshot.feature(item.owner);
                              return feature != nullptr && feature->makesCurve();
                            });
    // Where a click meets each face and each body vertex, for UI tests
    // (MITCAD_LOG_PICKS): a point snapped onto a face (mitcad#1549) or
    // onto a vertex of another component (mitcad#1550, the route of
    // GitHub mitcad/Mitcad#202); once as the pick starts.
    if (m_pickPlacesFilter != kSketch3dSourcePlaces) {
      m_pickPlacesFilter = kSketch3dSourcePlaces;
      logPickPlaces(m_pickPlacesFilter);
    }
  } else if (m_mode == Mode::Sketch && m_sketch3d != nullptr && m_sketch3d->isActive()) {
    // A 3D sketch's own points and curves (mitcad#1524).
    if (m_pickPlacesFilter == kSketch3dSourcePlaces || m_pickPlacesFilter == kSketch3dExtendPlaces) {
      m_pickPlacesFilter = SelectFilter();
    }
    const QString uid = m_sketch3d->uid();
    m_viewer->setPickFilter(SelectKind::SketchPoint | SelectKind::SketchCurve,
                            [uid](const SelectionItem& item) { return item.owner == uid; });
  } else if (m_mode == Mode::Sketch) {
    applySketchScope(drawing);
  } else {
    const bool flexPick = m_flexEdit != nullptr && m_flexEdit->picking();
    if (flexPick) {
      // A Flex node pulled: what it can be put on, whatever the idle filter takes (mitcad#1713).
      m_viewer->setPickFilter(m_flexEdit->pickFilter());
    } else if (m_mode == Mode::Idle && m_renderWorkspace != nullptr && m_renderWorkspace->takesPicks()) {
      // The Render workspace's Look (mitcad#2013): bodies, faces or
      // components, as its Pick says.
      m_viewer->setPickFilter(m_renderWorkspace->pickFilter());
    } else {
      // Construction Geometry takes the construction curves too (mitcad#3075,
      // GitHub mitcad/Mitcad#1081): Intersection, Helix and Isoparametric
      // Curves hover and are selected as their features, as a path input
      // takes them. A joint drawn by its eye (mitcad#4351) hovers and is
      // selected by its frames whatever the filter, as its row selects it;
      // no other feature is picked in the view.
      const SelectFilter filter = idleFilter();
      const bool curves = bool(filter & kConstructionGeometry);
      m_viewer->setPickFilter(filter | SelectKind::Feature, [this, curves](const SelectionItem& item) {
        if (item.kind != SelectKind::Feature) {
          return true;
        }
        if (item.geometry == drawnJointGeometry()) {
          return m_mode == Mode::Idle;
        }
        const DocumentSnapshot::Feature* feature = m_snapshot.feature(item.owner);
        return curves && feature != nullptr && feature->makesCurve();
      });
    }
    // A surface body's free edge is picked as an edge of its own with no
    // command (mitcad#1955): a surfacing command started then takes it.
    // Not for a Flex node or an annotation, which take named edges only.
    m_viewer->setOpeningEdges(m_mode == Mode::Idle && !flexPick && !m_annotationPick);
    applyAnnotationPickFilter(); // an annotation's pick waited for
  }
  QElapsedTimer idleClock; // the Selection timing line's parts (mitcad#981)
  idleClock.start();
  m_idleMeasureMs = 0;
  updateIdleHighlights();
  m_idleHighlightMs = idleClock.restart();
  updateIdleCard();
  m_idleCardMs = idleClock.elapsed();
  updateCommandCard();
#ifdef MITCAD_MACOS_NATIVE_UI
  refreshNativeInspector();
#endif
}

// The view's highlights of the selection, the hovered and autoselected
// items, the print bed face shown, joints and annotations (updateIdleView;
// alone where only they change, mitcad#981).
void MainWindow::updateIdleHighlights() {
  // The items' shapes are read from the model, and such a read may wait with
  // the window's events running (idleDocument): this pass reads copies of its
  // own, never a member that what comes then may assign (mitcad#7748).
  const SelectionPasses::Pass pass = m_highlightPasses.begin(m_selection);
  const Selection& selection = pass.items;
  const Selection autoselectPreview = m_autoselectPreview;
  const SelectionItem printBedShown = m_printBedShown;
  const QStringList timelineHover = m_timelineHover;
  const QStringList timelineSelection = m_timelineSelection;
  const auto logTimelineHover = [this](const QString& hovered) {
    if (hovered != m_loggedTimelineHover) {
      m_loggedTimelineHover = hovered;
      qDebug().noquote() << QStringLiteral("Timeline hover highlighted: %1").arg(hovered);
    }
  };
  // What the Dependencies window's chosen row uses (mitcad#7005) is drawn
  // without the selection there was when the row was chosen: in the
  // selection's colour, the face a constraint uses would not be told from
  // the selected component it is on. That selection stays and is drawn again
  // when the row's highlight ends; one made since, beside the window
  // (mitcad#6964), is drawn with it. A Timeline cell or a joint's row under
  // the pointer takes its place until the pointer leaves.
  const bool rowHovered = m_mode == Mode::Idle && (!timelineHover.isEmpty() || m_jointHover.isValid());
  if (!m_usedGeometry.empty() && !rowHovered && selection == m_usedGeometrySelection) {
    logTimelineHover(QStringLiteral("none"));
    const std::vector<HighlightDisplay> used = noticeHighlights();
    if (m_highlightPasses.finish(pass)) {
      m_viewer->setHighlights(used);
    }
    return;
  }
  std::vector<HighlightDisplay> highlights;
  QStringList featureFaces; // "F4 1": a selected feature's faces (mitcad#28)
  QStringList featureInputs; // "Fillet1 edges 4": its picked edges (mitcad#957)
  // A feature's picked edges where they were (mitcad#957): lines in the
  // selection colour, dashed where the solids hide them, nothing picked on
  // them; a null shape when the feature kept none. `count` gets how many.
  const auto inputLines = [this](const SelectionItem& feature, int& count) {
    HighlightDisplay drawn{feature, featureInputLines(feature, &count), selectionColor()};
    drawn.inputLines = true;
    drawn.pickable = false;
    drawn.throughSolid = true;
    return drawn;
  };
  std::optional<SketchShapeBatch> batch(std::in_place, *this);
  for (const SelectionItem& item : selection) {
    if (item.kind == SelectKind::Profile && m_sketch->draggingGeometry() && item.owner == m_sketch->uid()) {
      continue; // retain the selection without rebuilding its face during a drag
    }
    if (item.kind == SelectKind::Feature && !jointEntry(item.owner).isEmpty()) {
      continue; // a joint makes no faces: its sides are shown (addJointHighlights)
    }
    if (item.kind != SelectKind::SketchConstraint && item.kind != SelectKind::SketchDimension) {
      const TopoDS_Shape shape = itemShape(item);
      if (item.kind == SelectKind::Feature) {
        NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
        TopExp::MapShapes(shape, TopAbs_FACE, faces);
        featureFaces << QStringLiteral("%1 %2").arg(item.owner).arg(faces.Extent());
      }
      HighlightDisplay shown{item, shape, selectionColor()};
      // Faces, features' faces, profiles, planes, bodies and components
      // filled in Selected face color (mitcad#4295); their boundaries, an
      // edge's, a curve's and a point's highlight in Selection color.
      shown.fillColor = selectedFaceColor();
      // A curve feature's curve is drawn as a selected edge is (mitcad#3074),
      // not inspected through the solids as a feature's faces are.
      shown.throughSolid = (item.kind == SelectKind::Feature && !isFeatureCurve(item)) ||
          (item.kind == SelectKind::Body && timelineSelection.contains(item.owner.section(QLatin1Char('.'), 0, 0)));
      if (item.kind == SelectKind::Face || item.kind == SelectKind::Edge) {
        shown.body = bodyShape(item.owner);
      }
      // No click outside a command takes a component (idleFilter has no
      // such kind): its highlight takes none, so that the view draws it
      // from its bodies' own presentations, not as a new object of all
      // their faces (mitcad#1631: the root component of a large design).
      if (item.kind == SelectKind::Component) {
        shown.pickable = false;
      }
      // A Fillet's or Chamfer's picked edges where they were, its faces
      // in a colour apart from them (mitcad#957).
      int inputCount = 0;
      HighlightDisplay lines = item.kind == SelectKind::Feature ? inputLines(item, inputCount) : HighlightDisplay{};
      if (!lines.shape.IsNull()) {
        shown.color = kFeatureFacesColor;
        shown.fillColor = QColor(); // filled in that colour too
        const DocumentSnapshot::Feature* feature = m_snapshot.feature(item.owner);
        featureInputs << QStringLiteral("%1 edges %2").arg(feature ? feature->name : item.owner).arg(inputCount);
      }
      // A face, edge or vertex of a hidden body whose nested copies are
      // drawn: on the copies only, not where the hidden body is
      // (mitcad#3758).
      if (!onHiddenNestSource(item)) {
        highlights.push_back(std::move(shown));
      }
      if (!lines.shape.IsNull()) {
        highlights.push_back(std::move(lines));
      }
    }
  }
  // The selected faces and edges on the nested copies of their bodies too
  // (mitcad#3698).
  addNestCopyHighlights(highlights);
  for (const SelectionItem& item : autoselectPreview) {
    if (!selection.contains(item)) {
      highlights.push_back({item, itemShape(item), hoverColor()});
    }
  }
  // A body's print bed face while a face's context menu is open
  // (mitcad#731); it takes no clicks.
  if (printBedShown.isValid()) {
    HighlightDisplay shown{printBedShown, itemShape(printBedShown), kPrintBedColor};
    shown.pickable = false;
    shown.body = bodyShape(printBedShown.owner);
    highlights.push_back(std::move(shown));
  }
  QStringList hoverFaces;
  if (m_mode == Mode::Idle) for (const QString& uid : timelineHover) {
    const auto* feature = m_snapshot.feature(uid);
    if (!feature || feature->index >= m_snapshot.marker || !feature->succeeded() || feature->suppressed) continue;
    SelectionItem item{SelectKind::Feature, uid, QString(), QString(), m_snapshot.firstOccurrence(feature->component)};
    const TopoDS_Shape shape = itemShape(item);
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
    TopExp::MapShapes(shape, TopAbs_FACE, faces);
    hoverFaces << QStringLiteral("%1 %2").arg(uid).arg(faces.Extent());
    const bool alreadySelected = selection.contains(item) || timelineSelection.contains(uid) ||
        std::any_of(selection.cbegin(), selection.cend(), [&uid](const SelectionItem& selected) {
          return selected.kind == SelectKind::Body && selected.owner.section(QLatin1Char('.'), 0, 0) == uid;
        });
    if (alreadySelected) continue;
    // The hover's colour and look, as a hovered Browser row's bodies
    // (mitcad#1041, setBrowserHover): in sight as the view's hover, fainter
    // through what hides them, with their outlines; still the feature's own
    // faces, not whole bodies.
    HighlightDisplay shown{item, shape, hoverColor()};
    shown.pickable = false;
    shown.hoverLook = true;
    // The hovered Fillet's or Chamfer's picked edges too (mitcad#957).
    int inputCount = 0;
    HighlightDisplay lines = inputLines(item, inputCount);
    if (!lines.shape.IsNull()) {
      shown.color = kFeatureFacesHoverColor;
      // How many picked edges are drawn, in the log too (mitcad#1076).
      hoverFaces.last() += QStringLiteral(" (edges %1)").arg(inputCount);
    }
    highlights.push_back(std::move(shown));
    if (!lines.shape.IsNull()) {
      highlights.push_back(std::move(lines));
    }
  }
  logTimelineHover(hoverFaces.isEmpty() ? QStringLiteral("none") : hoverFaces.join(QStringLiteral(", ")));
  // The places of a notice under the pointer (mitcad#1327).
  for (HighlightDisplay& place : rowHovered ? noticePlaceHighlights() : noticeHighlights()) {
    highlights.push_back(std::move(place));
  }
  // The selected joints' sides and frames, and the hovered joint row's
  // (mitcad#523).
  addJointHighlights(highlights);
  // The picks of the annotations highlighted (mitcad#702).
  addAnnotationHighlights(highlights);
  batch.reset();
  if (!m_highlightPasses.finish(pass)) {
    return; // the view shows a newer selection's already
  }
  m_viewer->setHighlights(highlights);
  const QString logged = featureFaces.isEmpty() ? QStringLiteral("none") : featureFaces.join(QStringLiteral(", "));
  if (logged != m_loggedFeatureFaces) {
    m_loggedFeatureFaces = logged;
    qDebug().noquote() << QStringLiteral("Feature faces highlighted: %1").arg(logged);
  }
  // The selected features' picked edges drawn where they were (mitcad#957).
  const QString loggedInputs =
      featureInputs.isEmpty() ? QStringLiteral("none") : featureInputs.join(QStringLiteral(", "));
  if (loggedInputs != m_loggedFeatureInputs) {
    m_loggedFeatureInputs = loggedInputs;
    qDebug().noquote() << QStringLiteral("Feature inputs highlighted: %1").arg(loggedInputs);
  }
}

namespace {

// A profile, sketch curve, point, constraint or dimension: an item of a
// sketch that the card names in words (mitcad#1741).
bool isSketchItem(SelectKind kind) {
  return kind == SelectKind::Profile || kind == SelectKind::SketchCurve || kind == SelectKind::SketchPoint ||
         kind == SelectKind::SketchConstraint || kind == SelectKind::SketchDimension;
}

} // namespace

// The card's reads off the UI thread (mitcad#4944, SelectionCardReads): a
// read not answered yet is wanted, and one batch of the wanted reads runs
// on the model's worker once the card is built; its answers build the card
// again.
std::optional<QString> MainWindow::cardRead(const QString& key, const QJsonObject& request) {
  QString text;
  if (m_cardReads.answer(key, request, text)) {
    return text;
  }
  scheduleCardReads();
  return std::nullopt;
}

void MainWindow::scheduleCardReads() {
  // After what the selection's change does now (the actions' checks read
  // the model too, which would make the batch give way at once).
  if (m_cardReadsQueued) {
    return;
  }
  m_cardReadsQueued = true;
  QTimer::singleShot(0, this, [this] {
    m_cardReadsQueued = false;
    startCardReads();
  });
}

void MainWindow::startCardReads() {
  if (!m_cardReads.wanted() || m_cardReads.running()) {
    // One batch at a time: a running one's end starts the next (one of an
    // older selection was asked to stop, clearCardReads).
    return;
  }
  if (m_documentSession->busy()) {
    // Another job computes the model: once it is done.
    m_documentSession->whenIdle(this, [this] { scheduleCardReads(); });
    return;
  }
  const SelectionCardReads::Batch batch = m_cardReads.take();
  if (batch.isEmpty()) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Selection card reads: %1 asked off the UI thread (%2 for this selection)")
                            .arg(batch.keys.size())
                            .arg(m_cardReads.asked());
  // The answers as the worker reads them, taken here when the job ends
  // (also when it gave way part way: those read are kept).
  struct Answers {
    std::mutex lock;
    QVector<std::pair<int, QString>> read;
  };
  auto answers = std::make_shared<Answers>();
  const auto read = [answers](int index, const QJsonValue& answer, const QString& error) {
    // Empty: the model refused it ("Measurements unavailable").
    QString text;
    if (error.isEmpty()) {
      text = QString::fromUtf8(answer.isArray() ? QJsonDocument(answer.toArray()).toJson(QJsonDocument::Compact)
                                                : compactJson(answer.toObject()));
    }
    const std::lock_guard<std::mutex> guard(answers->lock);
    answers->read.append({index, text});
  };
  QElapsedTimer clock;
  clock.start();
  const auto done = [this, batch, answers, clock](const DocumentSession::AsyncResult& outcome) {
    // What gave way to a change of the design is told here after it
    // (mitcad#7910): its answers are of the design before, and are read
    // again.
    if (!outcome.modelChanged) {
      const std::lock_guard<std::mutex> guard(answers->lock);
      for (const auto& [index, text] : answers->read) {
        m_cardReads.give(batch, index, text);
      }
    }
    const bool stopped = outcome.cancelled || outcome.modelChanged;
    if (!m_cardReads.finish(batch, stopped)) {
      return;
    }
    if (batch.generation != m_cardReads.generation()) {
      qDebug().noquote() << QStringLiteral("Selection card reads of an earlier selection dropped after %1 ms")
                                .arg(clock.elapsed());
    } else {
      qDebug().noquote() << QStringLiteral("Selection card reads %1 in %2 ms")
                                .arg(stopped ? QStringLiteral("stopped") : QStringLiteral("done"))
                                .arg(clock.elapsed());
    }
    if (m_idleInfo != nullptr) {
      updateIdleCard();
#ifdef MITCAD_MACOS_NATIVE_UI
      refreshNativeInspector();
#endif
    }
    if (m_cardReads.wanted()) {
      scheduleCardReads();
    }
  };
  // The view keeps clicks while the reads hold the document: a click asks
  // them to stop and is taken at once after (busyChanged, clickedAt). A
  // command's inputs say themselves whether they keep them.
  const bool keepClicks = m_mode == Mode::Idle && !m_session;
  if (keepClicks) {
    m_viewer->setKeepsBusyClicks(true, true);
  }
  m_cardReadsStarting = true;
  const bool started = m_documentSession->queriesAsync(QStringLiteral("selection card"), batch.requests, read,
                                                       this, done);
  m_cardReadsStarting = false;
  if (started) {
    m_cardReadsJob = m_documentSession->activeJob();
  }
  if (m_cardReadsJob == nullptr && keepClicks) {
    m_viewer->setKeepsBusyClicks(false); // no job holds the view
  }
  if (!started) {
    m_cardReads.finish(batch, true); // asked again once the model is free
    m_documentSession->whenIdle(this, [this] { scheduleCardReads(); });
  }
}

void MainWindow::clearCardReads() {
  m_cardReads.clear();
  // A batch of the earlier selection need not run to its end.
  if (m_cardReadsJob != nullptr && m_documentSession->activeJob() == m_cardReadsJob) {
    m_documentSession->cancelJob();
  }
}

QString MainWindow::pendingCardLines(int count, bool say) const {
  QStringList lines;
  for (int i = 0; i < std::max(1, count); ++i) {
    // Each line's room kept, so nothing moves when the values come.
    lines << QStringLiteral("&nbsp;");
  }
  if (say && m_idleBusy != nullptr && m_idleBusy->shown()) {
    lines[0] = tr("Measuring…").toHtmlEscaped();
  }
  return lines.join(QStringLiteral("<br>"));
}

QJsonObject MainWindow::idleSketchAnswer(const QString& uid, bool* pending) {
  // The sketch query's answer, once per sketch while the selection stays.
  const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
  if (feature == nullptr || !feature->isSketch()) {
    return {};
  }
  const std::optional<QString> answer = cardRead(
      QStringLiteral("sketch answer:") + uid, {{QStringLiteral("query"), QStringLiteral("sketch")}, {QStringLiteral("uid"), uid}});
  if (!answer) {
    if (pending != nullptr) {
      *pending = true;
    }
    return {};
  }
  // Empty: named without measurements.
  return QJsonDocument::fromJson(answer->toUtf8()).object();
}

QString MainWindow::sketchItemBlock(const SelectionItem& item) {
  // In the design's unit (mitcad#2787): a unit change shows the same pick
  // anew; with or without a profile's Area line (mitcad#4624).
  const QString key = QStringLiteral("sketch item:%1:%2:%3:%4:%5")
                          .arg(static_cast<unsigned>(item.kind))
                          .arg(item.owner, item.name, m_snapshot.lengthUnit)
                          .arg(m_cardFields.area ? 1 : 0);
  QString kept;
  if (m_cardReads.kept(key, kept)) {
    return kept;
  }
  bool pending = false;
  const QJsonObject sketchAnswer = idleSketchAnswer(item.owner, &pending);
  const DocumentSnapshot::Feature* feature = m_snapshot.feature(item.owner);
  MeasurementLines shown;
  shown.area = m_cardFields.area;
  const SketchItemCard card = sketchItemCard(item, sketchAnswer, feature != nullptr ? feature->name : QString(),
                                             [](const QString& type) { return sketch::constraintName(type); },
                                             m_snapshot.lengthUnit, shown);
  QString block = QStringLiteral("<b>%1</b>").arg(card.title.toHtmlEscaped());
  if (pending) {
    // Its heading now, what it measures once the sketch is read
    // (mitcad#4944); not kept until then.
    return block + QStringLiteral("<br>%1").arg(pendingCardLines(1));
  }
  if (!card.measurements.isEmpty()) {
    block += QStringLiteral("<br>%1").arg(card.measurements);
  }
  m_cardReads.keep(key, block);
  return block;
}

QJsonObject MainWindow::sketchItemMeasured(const SelectionItem& item, bool* pending) {
  const QJsonObject sketchAnswer = idleSketchAnswer(item.owner, pending);
  if (sketchAnswer.isEmpty()) {
    return {};
  }
  return sketchItemCard(item, sketchAnswer, QString(), {}, m_snapshot.lengthUnit).measured;
}

std::optional<QJsonObject> MainWindow::idleMeasureAnswer(const SelectionItem& item, bool* pending) {
  // With its occurrence (mitcad#646): a component placed more than once is
  // measured in the occurrence picked.
  // An open edge by its opening and its point (mitcad#6374).
  QJsonObject reference = isFreeEdge(item) ? freeEdgeReference(item) : item.reference().toObject();
  if (!item.occurrence.isEmpty()) {
    reference.insert(QStringLiteral("occurrence"), item.occurrence);
  }
  // Where an explode view shows it (mitcad#2328).
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("measure")}, {QStringLiteral("a"), reference}};
  const QJsonObject exploded = shownExplode();
  if (!exploded.isEmpty()) {
    request.insert(QStringLiteral("explode"), exploded);
  }
  // The answer itself, in mm (the texts follow the design's unit and the
  // card's lines when they are shown); an empty text when it failed. Read
  // off the UI thread (mitcad#4944).
  const QString key = QStringLiteral("measure:") + QString::fromUtf8(compactJson(request));
  const std::optional<QString> stored = cardRead(key, request);
  if (!stored) {
    if (pending != nullptr) {
      *pending = true;
    }
    return std::nullopt;
  }
  if (stored->isEmpty()) {
    return std::nullopt;
  }
  return QJsonDocument::fromJson(stored->toUtf8()).object().value(QStringLiteral("a")).toObject();
}

std::optional<QVector<QPair<QString, PlacedBodyValues>>> MainWindow::idlePlacedBodies(const SelectionItem& item,
                                                                                      bool* pending) {
  // The bodies as Physical Properties counts them (mitcad#1095): a body asked
  // for by its uid comes at each of its placements, of which the one picked
  // is taken below; a component's bodies in the occurrence picked through,
  // its sub-components' included.
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("properties")}};
  if (item.kind == SelectKind::Body) {
    request.insert(QStringLiteral("bodies"), QJsonArray{item.owner});
  } else if (item.kind == SelectKind::Component && !(item.owner.isEmpty() && item.occurrence.isEmpty())) {
    QJsonObject component;
    if (!item.owner.isEmpty()) {
      component.insert(QStringLiteral("component"), item.owner);
    }
    if (!item.occurrence.isEmpty()) {
      component.insert(QStringLiteral("occurrence"), item.occurrence);
    }
    request.insert(QStringLiteral("components"), QJsonArray{component});
  } else {
    return std::nullopt;
  }
  const QString key = QStringLiteral("properties:") + QString::fromUtf8(compactJson(request));
  const std::optional<QString> stored = cardRead(key, request); // off the UI thread (mitcad#4944)
  if (!stored) {
    if (pending != nullptr) {
      *pending = true;
    }
    return std::nullopt;
  }
  if (stored->isEmpty()) {
    return std::nullopt;
  }
  const QJsonObject answer = QJsonDocument::fromJson(stored->toUtf8()).object();
  // Masses as Physical Properties writes them: in the design's unit system
  // and decimals (mitcad#2905, mitcad#3189).
  m_idleMassImperial = answer.value(QStringLiteral("units")).toString() == QStringLiteral("imperial");
  const QJsonValue decimals = answer.value(QStringLiteral("decimals"));
  m_idleMassDecimals = decimals.isDouble()
                           ? std::optional<int>(std::clamp(decimals.toInt(), 0, kPropertiesMaxDecimals))
                           : std::nullopt;
  QHash<QString, QString> materialNames;
  for (const auto& [id, shown] : physicalMaterials()) {
    materialNames.insert(id, shown);
  }
  QVector<QPair<QString, PlacedBodyValues>> placed;
  for (const QJsonValue& value : answer.value(QStringLiteral("bodies")).toArray()) {
    const QJsonObject entry = value.toObject();
    const auto number = [&entry](const char* field) -> std::optional<double> {
      const QJsonValue found = entry.value(QLatin1String(field));
      return found.isDouble() ? std::optional<double>(found.toDouble()) : std::nullopt;
    };
    PlacedBodyValues body;
    body.volume = number("volume");
    body.area = number("area");
    // The material in effect at this placement: the body's own, else the
    // nearest component default up its occurrence path (an occurrence's
    // override included). None set anywhere: no material and no mass, as
    // Physical Properties says (mitcad#1817), never the built-in default's.
    const QString materialId = entry.value(QStringLiteral("material")).toString();
    // A mass entered by hand counts without a material, and a body a
    // component's or an occurrence's override stands for adds that
    // override's share (`counted_mass`), as Physical Properties' total
    // counts it (mitcad#5822).
    const bool manual = entry.contains(QStringLiteral("mass_override"));
    const bool covered = entry.value(QStringLiteral("covered_by")).isDouble();
    body.noMaterial =
        !manual && !covered && (entry.value(QStringLiteral("no_material")).toBool() || materialId.isEmpty());
    if (!body.noMaterial) {
      body.mass = number("counted_mass") ? number("counted_mass") : number("mass");
      if (!materialId.isEmpty()) {
        body.material =
            materialNames.value(materialId, entry.value(QStringLiteral("material_name")).toString(materialId));
      }
    }
    // The body at its placement: its uid and occurrence path by uids
    // ("O1/O4", none in the root), as a selected item's occurrence.
    const QString placement =
        entry.value(QStringLiteral("uid")).toString() + QLatin1Char('@') + entry.value(QStringLiteral("path")).toString();
    placed.append(qMakePair(placement, body));
  }
  if (item.kind == SelectKind::Component) {
    return placed;
  }
  // A body: the placement it was picked through; a body placed once is that
  // placement whatever the pick says of it.
  const QString picked = item.owner + QLatin1Char('@') + item.occurrence;
  for (const auto& body : placed) {
    if (body.first == picked) {
      return QVector<QPair<QString, PlacedBodyValues>>{body};
    }
  }
  if (placed.size() == 1) {
    return placed;
  }
  return std::nullopt;
}

std::optional<bool> MainWindow::pairShownFlat() {
  // The measure query measures a face, edge or vertex on the folded sheet,
  // not where a shown Flat Pattern draws it; Measure refuses such picks
  // (mitcad#5421).
  const auto onBody = [](const SelectionItem& item) {
    return item.kind == SelectKind::Face || item.kind == SelectKind::Edge || item.kind == SelectKind::Vertex;
  };
  if (std::none_of(m_selection.cbegin(), m_selection.cend(), onBody)) {
    return false;
  }
  const std::optional<QString> answer = cardRead(QStringLiteral("sheet bodies"),
                                                 {{QStringLiteral("query"), QStringLiteral("sheet_bodies")}});
  if (!answer) {
    return std::nullopt;
  }
  for (const QJsonValue& value : QJsonDocument::fromJson(answer->toUtf8()).array()) {
    const QJsonObject sheet = value.toObject();
    const QJsonObject pattern = sheet.value(QStringLiteral("flat_pattern")).toObject();
    if (pattern.value(QStringLiteral("shown")).toBool() &&
        pattern.value(QStringLiteral("status")).toString() == QStringLiteral("valid") &&
        std::any_of(m_selection.cbegin(), m_selection.cend(), [&](const SelectionItem& item) {
          return onBody(item) && item.owner == sheet.value(QStringLiteral("body")).toString();
        })) {
      return true;
    }
  }
  return false;
}

QString MainWindow::idleMassText(double kilograms) const {
  return propertiesMassText(kilograms, m_idleMassImperial ? PropertiesSystem::Imperial : PropertiesSystem::Metric,
                            m_idleMassDecimals);
}

QStringList MainWindow::idleTotalLines(bool* pending) {
  const SelectionCardFields& fields = m_cardFields;
  if (!fields.totals) {
    return {};
  }
  const Selection selection = m_selection; // the reads below may wait (mitcad#7748)
  // The picks the card's blocks leave out are left out here too: those of
  // a feature selected on the timeline.
  const auto counted = [this](const SelectionItem& item) {
    return !m_timelineSelection.contains(item.owner) &&
           !(item.kind == SelectKind::Body && m_timelineSelection.contains(item.owner.section(QLatin1Char('.'), 0, 0)));
  };
  int edges = 0;
  int curves = 0;
  int faces = 0;
  int profiles = 0;
  int bodies = 0;
  bool components = false;
  for (const SelectionItem& item : selection) {
    if (!counted(item)) {
      continue;
    }
    switch (item.kind) {
    case SelectKind::Edge: ++edges; break;
    case SelectKind::SketchCurve: ++curves; break;
    case SelectKind::Face: ++faces; break;
    case SelectKind::Profile: ++profiles; break;
    case SelectKind::Body: ++bodies; break;
    case SelectKind::Component:
      ++bodies;
      components = true;
      break;
    default: break;
    }
  }
  const bool bodyTotals = bodies >= 2 && (fields.area || fields.volume || fields.mass);
  if (edges < 2 && curves < 2 && (faces < 2 || !fields.area) && (profiles < 2 || !fields.area) && !bodyTotals) {
    return {};
  }
  // Every eligible pick, not only the card's first eight; a whole large
  // design selected (mitcad#1631) is not measured item by item.
  constexpr int kMostTotalled = 2000;
  if (edges + curves + faces + profiles + bodies > kMostTotalled) {
    return {tr("No totals: more than %1 items are selected").arg(kMostTotalled)};
  }
  const auto number = [](const QJsonObject& measured, const char* field) -> std::optional<double> {
    const QJsonValue found = measured.value(QLatin1String(field));
    return found.isDouble() ? std::optional<double>(found.toDouble()) : std::nullopt;
  };
  // A scope of one pick only says that it is there (which totals of the
  // same quantity name what they add); it needs no value. Each pick asks
  // only what a shown total needs (cardTotalReads, mitcad#4944), off the UI
  // thread: while a value is still to come the totals keep their room.
  bool waiting = false;
  SelectionTotals totals;
  for (const SelectionItem& item : selection) {
    if (!counted(item)) {
      continue;
    }
    const int scopePicks = item.kind == SelectKind::Edge ? edges
                           : item.kind == SelectKind::Face ? faces
                                                           : bodies;
    const bool wholeOpening = isOpeningEdge(item) && !isFreeEdge(item);
    const CardPickReads reads = cardTotalReads(item.kind, wholeOpening, scopePicks, fields, components);
    switch (item.kind) {
    case SelectKind::Edge: {
      std::optional<double> length;
      if (reads.measure) { // not a whole opening, no pick of the measure query
        if (const std::optional<QJsonObject> measured = idleMeasureAnswer(item, &waiting)) {
          length = number(*measured, "length");
        }
      }
      totals.addLength(SelectionTotals::Scope::Edges, length);
      break;
    }
    case SelectKind::SketchCurve: {
      std::optional<double> length;
      if (curves >= 2) {
        const QJsonObject measured = sketchItemMeasured(item, &waiting);
        length = number(measured, "length");
        // A full circle's length, which its block shows as its radius and
        // diameter.
        const QJsonValue radius = measured.value(QStringLiteral("circle")).toObject().value(QStringLiteral("radius"));
        if (!length && radius.isDouble()) {
          length = 2.0 * std::acos(-1.0) * radius.toDouble();
        }
      }
      totals.addLength(SelectionTotals::Scope::Curves, length);
      break;
    }
    case SelectKind::Face: {
      std::optional<double> area;
      if (reads.measure) {
        if (const std::optional<QJsonObject> measured = idleMeasureAnswer(item, &waiting)) {
          area = number(*measured, "area");
        }
      }
      totals.addArea(SelectionTotals::Scope::Faces, area);
      break;
    }
    case SelectKind::Profile: {
      std::optional<double> area;
      if (profiles >= 2 && fields.area) {
        area = number(sketchItemMeasured(item, &waiting), "area");
      }
      totals.addArea(SelectionTotals::Scope::Profiles, area);
      break;
    }
    case SelectKind::Body: {
      if (!bodyTotals) {
        totals.addBodies(std::nullopt);
        break;
      }
      // Its volume and area as its block measures them, where a total of
      // either shows; its mass, its material and its placement's key from
      // the properties query where they are needed: a mass, or a component
      // picked too that may place it again.
      PlacedBodyValues values;
      if (reads.measure) {
        const std::optional<QJsonObject> measured = idleMeasureAnswer(item, &waiting);
        if (!measured) {
          totals.addBodies(std::nullopt);
          break;
        }
        values.volume = number(*measured, "volume");
        values.area = number(*measured, "area");
      }
      QString key = item.owner + QLatin1Char('@') + item.occurrence;
      if (reads.properties) {
        const auto placed = idlePlacedBodies(item, &waiting);
        if (!placed || placed->isEmpty()) {
          totals.addBodies(std::nullopt);
          break;
        }
        key = placed->first().first;
        values.mass = placed->first().second.mass;
        values.noMaterial = placed->first().second.noMaterial;
        values.material = placed->first().second.material;
      }
      totals.addBodies(QVector<QPair<QString, PlacedBodyValues>>{{key, values}});
      break;
    }
    case SelectKind::Component:
      totals.addBodies(reads.properties ? idlePlacedBodies(item, &waiting) : std::nullopt);
      break;
    default: break;
    }
  }
  if (waiting) {
    if (pending != nullptr) {
      *pending = true;
    }
    return {pendingCardLines(1)};
  }
  return totals.lines(fields, m_snapshot.lengthUnit, m_snapshot.lengthDisplay,
                      [this](double kilograms) { return idleMassText(kilograms); });
}

// The idle card's text: the selection, its measurements (measured once per
// selection, m_idleMeasurements) and the selected features' and joints'
// cards (updateIdleView).
SketchPlaneText MainWindow::sketchPlaneLine(const QString& uid) {
  if (const auto kept = m_sketchPlaneTexts.constFind(uid); kept != m_sketchPlaneTexts.cend()) {
    return *kept;
  }
  // Only a planar sketch has a plane; the definition is not read while a
  // job computes the model (it would wait for it).
  const DocumentSnapshot::Feature* feature = m_snapshot.feature(uid);
  if (feature == nullptr || !feature->isSketch()) {
    return {};
  }
  if (modelBusy()) {
    return m_lastSketchPlaneTexts.value(uid); // read again when it is done
  }
  SketchPlaneText plane;
  try {
    // Where it lies alone (mitcad#5910): the feature query's def wrote out
    // every entity too, at each selection of a dense drawing's sketch and
    // each entry into sketch mode.
    const QJsonObject definition =
        queryObject({{QStringLiteral("query"), QStringLiteral("sketch_plane_def")}, {QStringLiteral("uid"), uid}});
    // A placement value as Redefine Sketch Plane shows it: the sketch's
    // own parameter's expression, a borrowed one by name.
    plane = sketchPlaneText(definition, uid, m_snapshot,
                            [this, &uid](const QJsonValue& value) { return valueText(value, uid); });
  } catch (const std::exception&) {
    return {}; // asked again after the next change
  }
  m_sketchPlaneTexts.insert(uid, plane);
  m_lastSketchPlaneTexts.remove(uid);
  return plane;
}

void MainWindow::forgetSketchPlaneTexts() {
  for (auto it = m_sketchPlaneTexts.cbegin(); it != m_sketchPlaneTexts.cend(); ++it) {
    m_lastSketchPlaneTexts.insert(it.key(), it.value());
  }
  m_sketchPlaneTexts.clear();
}

QString MainWindow::sketchPlaneHtml(const SketchPlaneText& plane) const {
  if (plane.text.isEmpty()) {
    return {};
  }
  return plane.lost ? QStringLiteral("<span style='color:%1'>%2</span>")
                          .arg(warningColor(m_idleInfo != nullptr ? m_idleInfo->palette() : palette()).name(),
                               plane.text.toHtmlEscaped())
                    : plane.text.toHtmlEscaped();
}

void MainWindow::readTogether(const std::function<void()>& reads) {
  QHash<QString, QJsonValue> answers;
  QHash<QString, QJsonValue>* const callerMemo = m_queryMemo;
  if (callerMemo == nullptr) {
    m_queryMemo = &answers;
  }
  const auto restore = qScopeGuard([this, callerMemo] { m_queryMemo = callerMemo; });
  reads();
}

void MainWindow::updateIdleCard() {
  // Each of the card's reads of the model answered once (mitcad#5833): a
  // selected sketch's card read its whole definition twice, for its
  // summary (featurePresentation) and for what it lies on
  // (sketchPlaneLine); a dense drawing's 50 192 entities were written out
  // and parsed again for each, in the selection before sketch mode. The
  // card only reads, so the answers hold until it is made; a caller's memo
  // (the actions' update) is used as it is and kept.
  QHash<QString, QJsonValue> cardReads;
  QHash<QString, QJsonValue>* const callerMemo = m_queryMemo;
  if (callerMemo == nullptr) {
    m_queryMemo = &cardReads;
  }
  struct RestoreMemo {
    MainWindow* window;
    QHash<QString, QJsonValue>* memo;
    ~RestoreMemo() { window->m_queryMemo = memo; }
  } restoreMemo{this, callerMemo};
  // As updateIdleHighlights: items of its own, as its reads may wait with
  // the window's events running (mitcad#7748).
  const SelectionPasses::Pass pass = m_cardPasses.begin(m_selection);
  const Selection& selection = pass.items;
  const QStringList timelineSelection = m_timelineSelection;
  QString toolTip;
  QString text = tr("<b>No command</b><br>Press S to search for a command, or right-click the "
                    "selection for the commands that fit it.");
  QStringList jointCards; // the selected joints' lines of the card (mitcad#523)
  QStringList sketchBlocks; // the selected sketch items' blocks, logged (mitcad#1741)
  QStringList measuredBlocks; // the faces', edges' and bodies' measurements, logged (mitcad#2787)
  QStringList planeLines; // what the selected sketches lie on, logged (mitcad#4296)
  QStringList totalLines; // the selection's totals, logged (mitcad#4624)
  QString betweenBlock; // the two picks' values between them, logged (mitcad#6968)
  QString pairRow;      // its first row alone, for a sketch's palette (mitcad#8214)
  bool pairWaits = false; // that row is still to come
  // A sketch's line of what it lies on (mitcad#4296), under its name.
  const auto planeLine = [&](const QString& uid) -> QString {
    const DocumentSnapshot::Feature* sketch = m_snapshot.feature(uid);
    const SketchPlaneText plane = sketch == nullptr ? SketchPlaneText() : sketchPlaneLine(uid);
    if (plane.text.isEmpty()) {
      return {};
    }
    planeLines << QStringLiteral("%1: %2").arg(sketch->name, plane.text);
    return QStringLiteral("<br>") + sketchPlaneHtml(plane);
  };
  // A failed feature selected on the timeline has no faces to keep in the
  // selection: the timeline's selection alone has a card, with why it
  // failed (mitcad#961).
  const bool timelineOnly =
      selection.isEmpty() && std::any_of(timelineSelection.cbegin(), timelineSelection.cend(),
                                         [this](const QString& uid) { return m_snapshot.feature(uid) != nullptr; });
  const bool anySelected = !selection.isEmpty() || timelineOnly;
  if (anySelected) {
    QStringList featureNames;
    QStringList lines;
    QHash<QString, QString> featureCards;
    // A selected feature's card: a joint's sides (mitcad#523) and a Move
    // Face's motion (mitcad#531) have cards of their own, any other feature
    // its kind, component and sizes. A failed feature's card ends with a
    // red line of why, one with a warning a yellow one (mitcad#961).
    const auto featureCard = [&](const DocumentSnapshot::Feature& feature, QString* heading) {
      const QString status = featureStatusLine(feature.status, feature.error, errorColor(m_idleInfo->palette()),
                                               warningColor(m_idleInfo->palette()));
      // The card's level, for UI tests (mitcad#1040).
      if (!status.isEmpty()) {
        const QString line = QStringLiteral("%1: %2").arg(
            feature.name, noticeLevelName(featureStateLevel(featureState(feature.status))));
        if (line != m_loggedCardLevel) {
          m_loggedCardLevel = line;
          qDebug().noquote() << QStringLiteral("Selection card level %1").arg(line);
        }
      }
      const auto withStatus = [&status](const QString& card) {
        return status.isEmpty() ? card : QStringLiteral("%1<br>%2").arg(card, status);
      };
      const auto selected = std::find_if(selection.cbegin(), selection.cend(), [&feature](const SelectionItem& item) {
        return item.kind == SelectKind::Feature && item.owner == feature.uid;
      });
      if (selected != selection.cend()) {
        if (const QString joint = jointCardBlock(*selected); !joint.isEmpty()) {
          jointCards << joint;
          return withStatus(joint);
        }
        if (const QString moved = moveFaceCard(*selected); !moved.isEmpty()) {
          return withStatus(moved);
        }
      }
      return withStatus(featurePresentation(feature, m_snapshot, *this, *m_registry, heading) + planeLine(feature.uid));
    };
    for (const QString& uid : timelineSelection.mid(0, 8)) {
      if (const auto* feature = m_snapshot.feature(uid)) {
        featureNames << feature->shownName();
        lines << featureCard(*feature, nullptr);
      }
    }
    if (timelineSelection.size() > 8) featureNames << tr("%n more feature(s)", nullptr, timelineSelection.size() - 8);
    if (timelineSelection.isEmpty()) {
      // Browser and MCP feature selections use the same named heading.
      // Keep the ordinary counts of faces, bodies and other mixed items.
      Selection others;
      int featureCount = 0;
      for (const SelectionItem& selected : selection) {
        if (selected.kind == SelectKind::Feature) ++featureCount;
        else others.append(selected);
      }
      int named = 0;
      for (const SelectionItem& selected : selection.mid(0, 8)) {
        if (selected.kind != SelectKind::Feature) continue;
        if (const auto* feature = m_snapshot.feature(selected.owner)) {
          QString heading;
          featureCards.insert(selected.owner, featureCard(*feature, &heading));
          featureNames << (heading.isEmpty() ? feature->shownName() : heading);
          ++named;
        }
      }
      if (featureCount > named) featureNames << tr("%n more feature(s)", nullptr, featureCount - named);
      if (!featureNames.isEmpty() && !others.isEmpty()) featureNames << summarizeText(others);
    }
    text += tr("<br><br>Selected: %1").arg(featureNames.isEmpty() ? summarizeText(selection)
                                                              : featureNames.join(QStringLiteral(", ")).toHtmlEscaped());
    QStringList details;
    for (const SelectionItem& item : selection.mid(0, 8)) {
      if (timelineSelection.contains(item.owner) ||
          (item.kind == SelectKind::Body && timelineSelection.contains(item.owner.section(QLatin1Char('.'), 0, 0)))) continue;
      if (item.kind == SelectKind::Feature) {
        if (const auto* feature = m_snapshot.feature(item.owner)) {
          const QString presentation =
              featureCards.contains(item.owner) ? featureCards.value(item.owner) : featureCard(*feature, nullptr);
          lines << presentation;
          details << feature->shownName();
          continue;
        }
      }
      // In words (mitcad#1741): the card's tooltip.
      details << pickListText(item, m_snapshot);
      // A joint: its kind and what each side is on (mitcad#523).
      if (const QString joint = jointCardBlock(item); !joint.isEmpty()) {
        lines << joint;
        jointCards << joint;
        continue;
      }
      QString label = SelectionItem::kindText(item.kind);
      if (!label.isEmpty()) {
        label[0] = label[0].toUpper();
      }
      QString measurements;
      const bool measured =
          item.kind == SelectKind::Face || item.kind == SelectKind::Edge || item.kind == SelectKind::Body;
      // A single free edge (mitcad#1955) is measured as any edge
      // (mitcad#6374); a whole opening is named without measurements.
      const bool wholeOpening = isOpeningEdge(item) && !isFreeEdge(item);
      // Only what a shown line needs is asked (mitcad#4944, cardPickReads): a
      // body with Area and Volume off is not measured; and it is read off
      // the UI thread, the line's room kept until it comes.
      const CardPickReads reads = cardPickReads(item.kind, wholeOpening, m_cardFields);
      bool measuring = false; // the block says Measuring… once (pendingCardLines)
      if (reads.measure) {
        // In the design's unit (mitcad#2787), as Measure shows them, with the
        // lines Preferences shows (mitcad#4624): the answer is kept, so a
        // change of the unit, of the display of lengths (mitcad#3252) or of
        // the lines shows the same pick anew without asking again.
        MeasurementLines shown;
        shown.area = m_cardFields.area;
        shown.volume = m_cardFields.volume;
        bool pending = false;
        const std::optional<QJsonObject> answer = idleMeasureAnswer(item, &pending);
        if (pending) {
          measuring = true;
          const int expected = item.kind == SelectKind::Body ? (shown.area ? 1 : 0) + (shown.volume ? 1 : 0) : 1;
          measurements = pendingCardLines(expected);
        } else {
          measurements = answer ? selectionMeasurementText(*answer, m_snapshot.lengthUnit,
                                                           m_snapshot.lengthDisplay, shown)
                                : tr("Measurements unavailable");
        }
      }
      // A body's or component's Mass and Material where Preferences shows
      // them (mitcad#4624): at the placement picked, the material in effect
      // there.
      if (reads.properties) {
        QStringList physical;
        bool pending = false;
        const auto placed = idlePlacedBodies(item, &pending);
        if (pending) {
          physical << pendingCardLines((m_cardFields.mass ? 1 : 0) + (m_cardFields.material ? 1 : 0),
                                      !measuring);
        } else if (placed) {
          QVector<PlacedBodyValues> values;
          for (const auto& body : *placed) {
            values.append(body.second);
          }
          physical = placedMassMaterialLines(values, m_cardFields.mass, m_cardFields.material,
                                             [this](double kilograms) { return idleMassText(kilograms); });
        } else {
          physical << tr("Mass and material unavailable");
        }
        if (!physical.isEmpty()) {
          measurements += (measurements.isEmpty() ? QString() : QStringLiteral("<br>")) +
                          physical.join(QStringLiteral("<br>"));
        }
      }
      if ((measured && !wholeOpening) || (item.kind == SelectKind::Component && !measurements.isEmpty())) {
        measuredBlocks << measurements;
      }
      // Its Component and Body lines as Preferences shows them (mitcad#4624):
      // a face, edge, vertex or body keeps its kind's heading without them.
      const QString owners = selectionOwnerText(item, m_snapshot, m_cardFields.component, m_cardFields.body);
      if (measured || item.kind == SelectKind::Vertex) {
        QString block = QStringLiteral("<b>%1</b>").arg(label.toHtmlEscaped());
        if (!owners.isEmpty()) {
          block += QStringLiteral("<br>%1").arg(owners);
        }
        if (!measurements.isEmpty()) {
          block += QStringLiteral("<br>%1").arg(measurements);
        }
        lines << block;
      } else if (item.kind == SelectKind::Component) {
        // Its path, with its Mass and Material where they are shown.
        QString block = QStringLiteral("<b>%1</b>").arg(pickListText(item, m_snapshot).toHtmlEscaped());
        if (!measurements.isEmpty()) {
          block += QStringLiteral("<br>%1").arg(measurements);
        }
        lines << block;
      } else if (const QString moved = moveFaceCard(item); !moved.isEmpty()) {
        lines << moved; // a Move Face's timeline cell (mitcad#531)
      } else if (isSketchItem(item.kind)) {
        // A profile, sketch curve, point, constraint or dimension in words,
        // with what it measures (mitcad#1741): never its key or id.
        lines << sketchItemBlock(item);
        sketchBlocks << lines.last();
      } else if (measurements.isEmpty()) {
        // A sketch's row: what it lies on under its path (mitcad#4296).
        lines << QStringLiteral("<b>%1</b>").arg(pickListText(item, m_snapshot).toHtmlEscaped()) +
                     (item.kind == SelectKind::Sketch ? planeLine(item.owner) : QString());
      } else {
        lines << QStringLiteral("<b>%1</b><br>%2").arg(label.toHtmlEscaped(), measurements);
      }
    }
    // Between exactly two picks that Measure takes (mitcad#6968): their
    // distance, angle and axes' and centers' distances from the query
    // Measure asks, in the design's unit and display of lengths.
    if (selection.size() == 2 && measurableInPair(selection[0]) && measurableInPair(selection[1])) {
      const bool faces = selection[0].kind == SelectKind::Face && selection[1].kind == SelectKind::Face;
      const LengthFormat format{m_snapshot.lengthUnit, m_snapshot.lengthDisplay};
      QJsonObject query{{QStringLiteral("query"), QStringLiteral("measure")},
                        {QStringLiteral("a"), pairReference(selection[0])},
                        {QStringLiteral("b"), pairReference(selection[1])}};
      if (faces) {
        details << tr("Maximum distance: largest nearest-face gap in either direction");
        query.insert(QStringLiteral("face_range"), true);
      }
      // Where an explode view shows them (mitcad#2328).
      if (const QJsonObject exploded = shownExplode(); !exploded.isEmpty()) {
        query.insert(QStringLiteral("explode"), exploded);
      }
      // Read off the UI thread (mitcad#4944): the heading at once, the
      // distances when they come. An empty answer: the model refused it.
      const std::optional<QString> answer =
          cardRead(QStringLiteral("between:") + QString::fromUtf8(compactJson(query)), query);
      const QJsonObject measured = answer ? QJsonDocument::fromJson(answer->toUtf8()).object() : QJsonObject();
      if (faces && !answer) {
        betweenBlock = tr("<b>Between faces</b>") + QStringLiteral("<br>") + pendingCardLines(1);
      } else if (faces) {
        QString pair = tr("<b>Between faces</b><br>Measurements unavailable");
        // No previous pair value survives a failed query or a refresh.
        const QJsonObject between = measured.value(QStringLiteral("between")).toObject();
        const auto length = [&format](double distance) { return lengthInUnit(distance, format).toHtmlEscaped(); };
        const QJsonValue minimum = between.value(QStringLiteral("distance"));
        const QJsonValue offset = between.value(QStringLiteral("offset"));
        if (minimum.isDouble() && std::isfinite(minimum.toDouble())) {
          if (offset.isDouble() && std::isfinite(offset.toDouble())) {
            pair = tr("<b>Between faces</b><br>Distance: <b>%1</b>").arg(length(offset.toDouble()));
            // Parallel planes can overlap outside their bounded faces.
            // Preserve the actual minimum too when it is longer.
            if (std::abs(minimum.toDouble() - offset.toDouble()) > 1e-6) {
              pair += tr("<br>Minimum distance: <b>%1</b>").arg(length(minimum.toDouble()));
            }
          } else {
            pair = tr("<b>Between faces</b><br>Minimum distance: <b>%1</b>").arg(length(minimum.toDouble()));
            const QJsonValue maximum = between.value(QStringLiteral("maximum_distance"));
            pair += maximum.isDouble() && std::isfinite(maximum.toDouble())
                        ? tr("<br>Maximum distance: <b>%1</b>").arg(length(maximum.toDouble()))
                        : tr("<br>Maximum distance: unavailable (requires convex planar polygons)");
          }
          // Their angle, and two round walls' axes (mitcad#6968).
          for (const QString& line : pairDirectionRows(between, format)) {
            pair += QStringLiteral("<br>") + line;
          }
        }
        betweenBlock = pair;
      } else if (const std::optional<bool> flat = pairShownFlat(); !answer || !flat) {
        pairWaits = true;
        betweenBlock = QStringLiteral("<b>%1</b><br>%2")
                           .arg(pairHeading(selection[0].kind, selection[1].kind).toHtmlEscaped(),
                                pendingCardLines(1));
      } else if (const QStringList rows = *flat ? QStringList() : pairRows(measured, format); !rows.isEmpty()) {
        // A pair without a distance has no block: never zero or an old value.
        pairRow = rows.first();
        betweenBlock = QStringLiteral("<b>%1</b><br>%2")
                           .arg(pairHeading(selection[0].kind, selection[1].kind).toHtmlEscaped(),
                                rows.join(QStringLiteral("<br>")));
      }
      if (!betweenBlock.isEmpty()) {
        lines << betweenBlock;
      }
    }
    // The totals of every compatible pick, the ones past the first eight
    // included (mitcad#4624), after the blocks.
    totalLines = idleTotalLines();
    if (!totalLines.isEmpty()) {
      lines << totalLines.join(QStringLiteral("<br>"));
    }
    text += QStringLiteral("<br><br>%1").arg(lines.join(QStringLiteral("<br><br>")));
    if (selection.size() > 8) {
      text += tr("<br><br>Showing the first 8 items.");
    }
    toolTip = details.join(QLatin1Char('\n'));
  }
  if (!m_cardPasses.finish(pass)) {
    return; // the card shows a newer selection already
  }
  // The edited sketch's palette shows its two selected points' Distance
  // while no tool runs (mitcad#8214): the card's own page is not in sight
  // there. Its row keeps its room while the answer is still to come.
  {
    const QString edited = m_mode == Mode::Sketch ? editingSketchUid() : QString();
    const bool spatial = !edited.isEmpty() && m_sketch3d != nullptr && m_sketch3d->isActive();
    const bool toolRuns =
        !edited.isEmpty() && (spatial ? m_sketch3d->toolActive() : m_sketch->tool() != nullptr);
    const bool points = !edited.isEmpty() && !toolRuns && selection.size() == 2 &&
                        std::all_of(selection.cbegin(), selection.cend(), [&edited](const SelectionItem& item) {
                          return item.kind == SelectKind::SketchPoint && item.owner == edited;
                        });
    const bool waits = points && pairWaits;
    const QString row = !points ? QString() : waits ? pendingCardLines(1) : pairRow;
    if (m_palette != nullptr) {
      m_palette->showPair(spatial ? QString() : row, waits);
    }
    if (m_palette3d != nullptr) {
      m_palette3d->showPair(spatial ? row : QString(), waits);
    }
  }
  m_idleInfo->setToolTip(toolTip);
  if (m_nativeUi || chromeStyle() == ChromeStyle::Floating) {
    // The card is for what there is to say: the selection, not the hint.
    text = anySelected ? text.mid(text.indexOf(QStringLiteral("<br><br>")) + 8) : QString();
  }
  m_idleInfo->setText(text);
  m_idleInfo->setVisible(!text.isEmpty());
  syncSelectionStepButtons(); // the arrows follow the selection (mitcad#5212)
  syncSelectionCardSettingsButton(anySelected && !text.isEmpty()); // mitcad#6009
  // The busy mark while a line waits for the model (mitcad#4944): shown
  // after about 300 ms, with the card. The lines below are logged once
  // nothing waits: what the card measured, not the room it keeps.
  const bool waiting = anySelected && m_cardReads.pending();
  if (m_idleBusy != nullptr) {
    // The mark shows and hides itself (BusyMark): only while a line waits.
    m_idleBusy->setBusy(waiting ? tr("Measuring…") : QString());
  }
  // What a person reads of the selected sketch items on it, for UI tests
  // (mitcad#1741).
  QString plain = sketchBlocks.join(QStringLiteral("<br>"));
  plain.replace(QStringLiteral("<br>"), QStringLiteral(" | "));
  plain.remove(QRegularExpression(QStringLiteral("<[^>]*>")));
  plain.replace(QStringLiteral("&lt;"), QStringLiteral("<"))
      .replace(QStringLiteral("&gt;"), QStringLiteral(">"))
      .replace(QStringLiteral("&amp;"), QStringLiteral("&"));
  if (!waiting && plain != m_loggedIdleCard) {
    m_loggedIdleCard = plain;
    qDebug().noquote() << QStringLiteral("Idle card sketch items: %1").arg(plain.isEmpty() ? QStringLiteral("none") : plain);
  }
  // What the selected sketches lie on (mitcad#4296), for UI tests.
  const QString planes = planeLines.join(QStringLiteral(" | "));
  if (planes != m_loggedIdlePlane) {
    m_loggedIdlePlane = planes;
    qDebug().noquote() << QStringLiteral("Idle card sketch plane: %1")
                              .arg(planes.isEmpty() ? QStringLiteral("none") : planes);
  }
  // What the card says of the selected joints, for UI tests.
  const QString cards = jointCards.join(QStringLiteral("; "))
                            .remove(QStringLiteral("<b>"))
                            .remove(QStringLiteral("</b>"));
  if (cards != m_loggedJointCard) {
    m_loggedJointCard = cards;
    if (!cards.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Joint card: %1").arg(cards);
    }
  }
  // What it measures of the selected faces, edges and bodies, in the
  // design's unit (mitcad#2787), for UI tests.
  QString measured = measuredBlocks.join(QStringLiteral("<br>"));
  measured.replace(QStringLiteral("<br>"), QStringLiteral(" | "));
  measured.remove(QRegularExpression(QStringLiteral("<[^>]*>")));
  measured = withPlainSpaces(measured); // the masses' nonbreaking ones (mitcad#7582)
  // The card's rows below the text stand elsewhere once the measurements
  // or totals read off the UI thread came in (mitcad#5991): a test that
  // took a button's place before would click where it was.
  bool rowsMoved = false;
  if (!waiting && measured != m_loggedIdleMeasurements) {
    rowsMoved = true;
    m_loggedIdleMeasurements = measured;
    qDebug().noquote() << QStringLiteral("Idle card measurements: %1")
                              .arg(measured.isEmpty() ? QStringLiteral("none") : measured);
  }
  // Between its two picks (mitcad#6968), for UI tests: "Between edges:
  // Minimum distance: 20 mm, Angle: 0°".
  QString between = betweenBlock;
  if (const auto heading = between.indexOf(QStringLiteral("<br>")); heading >= 0) {
    between.replace(heading, 4, QStringLiteral(": "));
  }
  between.replace(QStringLiteral("<br>"), QStringLiteral(", "));
  between.remove(QRegularExpression(QStringLiteral("<[^>]*>")));
  between.replace(QStringLiteral("&quot;"), QStringLiteral("\"")).replace(QStringLiteral("&amp;"), QStringLiteral("&"));
  if (!waiting && between != m_loggedIdleBetween) {
    m_loggedIdleBetween = between;
    qDebug().noquote() << QStringLiteral("Idle card between: %1")
                              .arg(between.isEmpty() ? QStringLiteral("none") : between);
  }
  // Its totals (mitcad#4624), for UI tests: "Total length: 5736 mm".
  QString totals = totalLines.join(QStringLiteral(" | "));
  totals.remove(QRegularExpression(QStringLiteral("<[^>]*>")));
  totals.replace(QStringLiteral("&amp;"), QStringLiteral("&"));
  totals = withPlainSpaces(totals);
  if (!waiting && totals != m_loggedIdleTotals) {
    rowsMoved = true;
    m_loggedIdleTotals = totals;
    qDebug().noquote() << QStringLiteral("Idle card totals: %1").arg(totals.isEmpty() ? QStringLiteral("none") : totals);
  }
  const bool rowsShown = (m_selectionCreate != nullptr && !m_selectionCreate->entries().isEmpty()) ||
                         (m_selectionComponent != nullptr && !m_selectionComponent->entries().isEmpty());
  if (rowsMoved && rowsShown && selection == m_selectionCardPlacesOf) {
    logSelectionCardPlaces(true);
  }
}

void MainWindow::showContextMenu(const QPoint& globalPosition, const SelectionItem& item) {
  if (modelBusy()) {
    qDebug() << "Context menu dropped: the model is computing";
    return; // asked for before a job began; a menu after it would surprise
  }
  // Shift + right-click where a sketch asks for a point: the Object snap menu
  // (mitcad#8194, MainWindowSketchSnapMenu.cpp); the point asked for and the
  // points picked stay.
  const Qt::KeyboardModifiers keys = m_viewer->contextMenuKeys();
  if (keys.testFlag(Qt::ShiftModifier) && !keys.testFlag(Qt::ControlModifier) && !keys.testFlag(Qt::AltModifier) &&
      openSketchSnapMenu(globalPosition)) {
    return;
  }
  if (!m_session && m_mode == Mode::Sketch && m_sketch->tool() != nullptr) {
    // A tool's own menu (mitcad#1540): Sketch Dimension's Center or
    // Tangent for a circle or arc and Driving or Driven.
    const std::vector<sketch::ToolMenuEntry> own = m_sketch->toolMenu(m_viewer->mapFromGlobal(globalPosition));
    if (!own.empty()) {
      QMenu toolMenu(this);
      QStringList shown;
      for (const sketch::ToolMenuEntry& entry : own) {
        if (entry.separatorBefore) {
          toolMenu.addSeparator();
        }
        QAction* action = toolMenu.addAction(entry.text);
        action->setCheckable(entry.checked);
        action->setChecked(entry.checked);
        connect(action, &QAction::triggered, &toolMenu, entry.run);
        shown << (entry.checked ? entry.text + QStringLiteral(" (current)") : entry.text);
      }
      qDebug().noquote() << QStringLiteral("Context menu: %1").arg(shown.join(QStringLiteral(" | ")));
      // Nothing after it: the design may close while it is open
      // (releaseMenusOf, mitcad#3341).
      execMenu(&toolMenu, globalPosition);
      return;
    }
    // A right click while a sketch tool runs is the tool's Esc, without a
    // menu (mitcad#1085): it ends the chain or the shape in progress (the
    // Line's chain), or the tool when nothing is in progress. A right drag
    // moves the view and never comes here (OcctViewer::mouseReleaseEvent).
    qDebug() << "Sketch right-click: Esc of the tool";
    m_sketch->cancel();
    return;
  }
  // A command whose picks apply at once (mitcad#3836: Project) ends with a
  // plain right-click as a sketch tool does, keeping what it applied; a
  // right drag moves the view and never comes here.
  if (m_session && m_session->def().appliesEachPick) {
    qDebug().noquote() << QStringLiteral("Sketch right-click: Esc of %1").arg(m_session->def().name);
    m_session->cancel();
    return;
  }
  QElapsedTimer menuClock;
  menuClock.start();
  qint64 selectMs = 0;
  QMenu menu(this);
  QStringList entries;
  const auto add = [&menu, &entries](QAction* action) {
    if (menu.actions().contains(action)) {
      return; // offered already (an edit panel also fitting the selection)
    }
    menu.addAction(action);
    entries << action->text().remove(QLatin1Char('&'));
  };
  const auto addCall = [&menu, &add](const QString& icon, const QString& text, std::function<void()> call) {
    QAction* action = new QAction(themeIcon(icon), text, &menu);
    connect(action, &QAction::triggered, &menu, std::move(call));
    add(action);
  };
  // The feature and sketch commands whose first input takes everything
  // selected; for a focused item (sketchMenuFocus, mitcad#5781) those that
  // take it alone as they start (commandTakesAlone).
  // Add Annotation… offered by the menu's own call on the one curve or
  // point (its arrow where it was right-clicked, mitcad#5780) is not
  // offered again as a fitting command (mitcad#5935).
  bool annotateOffered = false;
  const auto addFitting = [this, &menu, &entries, &add, &annotateOffered](const SelectionItem& alone) {
    // The sketch repair commands (Sketch repair for imported outlines,
    // mitcad#5835) go together into a Repair submenu, where the first of
    // them is in the registry's order: rarer entries in a submenu named by
    // their kind (docs/ui-conventions.md, "Context menus"), so that a lone
    // line's menu keeps to 36 rows (mitcad#5935). One of them alone stays
    // an entry of the menu itself.
    static const QStringList repairIds = {
        QStringLiteral("sketch.clean_up"),          QStringLiteral("sketch.join_open_ends"),
        QStringLiteral("sketch.close_with_line"),   QStringLiteral("sketch.remove_duplicates"),
        QStringLiteral("sketch.merge_regions"),     QStringLiteral("sketch.fit_lines_and_arcs"),
        QStringLiteral("sketch.check"),
    };
    const std::shared_ptr<void> reads = shareReads(QStringLiteral("context menu"));
    std::vector<QAction*> fitting;
    std::vector<QAction*> repairs;
    for (const auto& def : m_registry->commands()) {
      if (annotateOffered && def->id == QLatin1String("make.note")) {
        continue;
      }
      bool fits = false;
      if (alone.isValid()) {
        fits = commandTakesAlone(*def, alone);
      } else {
        const InputDef* input = def->primarySelection();
        // Hidden in the UI (mitcad#4451): never offered.
        fits = def->kind == CommandDef::Kind::Feature && input != nullptr && !def->hiddenInUi && isAvailable(*def) &&
               (!def->offeredFor || def->offeredFor(m_selection)) &&
               std::all_of(m_selection.begin(), m_selection.end(),
                           [input](const SelectionItem& s) { return input->takes(s); });
      }
      QAction* action = fits ? m_registry->action(def->id) : nullptr;
      if (action == nullptr || menu.actions().contains(action)) {
        continue;
      }
      if (repairIds.contains(def->id)) {
        // Its place among the others: the first repair command's.
        if (repairs.empty()) {
          fitting.push_back(nullptr);
        }
        repairs.push_back(action);
        continue;
      }
      fitting.push_back(action);
    }
    for (QAction* action : fitting) {
      if (action != nullptr) {
        add(action);
      } else if (repairs.size() == 1) {
        add(repairs.front());
      } else {
        QMenu* repair = menu.addMenu(themeIcon(QStringLiteral("mesh-repair")), tr("Repair"));
        QStringList shown;
        for (QAction* entry : repairs) {
          repair->addAction(entry);
          shown << entry->text().remove(QLatin1Char('&'));
        }
        entries << repair->title();
        // "Context menu Repair: Clean Up… | Join Open Ends… | …", for UI
        // tests.
        qDebug().noquote() << QStringLiteral("Context menu Repair: %1").arg(shown.join(QStringLiteral(" | ")));
      }
    }
  };
  // A lone line or a placed dimension right-clicked in the edited 2D sketch
  // (mitcad#5781): its menu holds what applies to it alone, without the
  // drawing tools, the sketch's own entries and the common ones.
  SelectionItem focus;
  // The sketch's general menu in sections (mitcad#6569): a separator before
  // the next one, never first in the menu nor right after another. A
  // focused item's menu keeps its own.
  const auto section = [&menu, &focus] {
    if (!focus.isValid() && !menu.isEmpty() && !menu.actions().constLast()->isSeparator()) {
      menu.addSeparator();
    }
  };

  if (m_session) {
    // Select Chain (mitcad#3013), first: an edge right-clicked while a
    // milling pick takes edges (Contour, 2D Chamfer, Pocket, Adaptive
    // Clearing) brings its whole outline.
    if (camChainOffered(item)) {
      addCall(QStringLiteral("select"), tr("Select Chain"), [this, item] { selectCamEdgeChain(item); });
      if (camPathOffered(item)) {
        addCall(QStringLiteral("select"), tr("Select Path to Here"), [this, item] { selectCamEdgePath(item); });
      }
      menu.addSeparator();
    }
    // Edit Form's edits on the picked cage edges (mitcad#1941).
    if (formEditOpen()) {
      addCall(QStringLiteral("form"), tr("Fill Hole"), [this] { applyFormEdit(QStringLiteral("fill_hole")); });
      addCall(QStringLiteral("form"), tr("Bridge"), [this] { applyFormEdit(QStringLiteral("bridge")); });
      menu.addSeparator();
    }
    addCall(QStringLiteral("ok"), tr("OK"), [this] { confirm(); });
    addCall(QStringLiteral("cancel"), tr("Cancel"), [this] { cancel(); });
  } else if (m_mode == Mode::PickPlane) {
    addCall(QStringLiteral("cancel"), tr("Cancel"), [this] { cancel(); });
  } else if (m_mode == Mode::Sketch) {
    // A dimension or a constraint's symbol right-clicked was selected
    // by the sketch (SketchController::viewerEvent): not the geometry
    // under it.
    if (item.isValid() && !m_selection.contains(item) &&
        !m_sketch->annotationAt(m_viewer->mapFromGlobal(globalPosition))) {
      // With Click adds to the selection in sketches (mitcad#1403) the
      // item joins the selection, so that the menu offers its commands for
      // all of them; a right click never clears it.
      Selection next = sketch::clickAddsToSelection() ? m_selection : Selection();
      next.append(item);
      // A block's instance whole, as a click takes it (mitcad#2110): its
      // menu is the instance's, not a lone line's (mitcad#6569).
      for (const SelectionItem& member : m_sketch->instanceSelection(item)) {
        if (!next.contains(member)) {
          next.append(member);
        }
      }
      setSelection(next);
    }
    focus = sketchMenuFocus(item, globalPosition);
    const bool focused = focus.isValid();
    if (focused) {
      // "Context menu for line c1 alone", for UI tests.
      qDebug().noquote() << QStringLiteral("Context menu for %1 %2 alone")
                                .arg(focus.kind == SelectKind::SketchCurve ? QStringLiteral("line")
                                                                           : QStringLiteral("dimension"),
                                     focus.name);
    }
    // Repeat <the sketch's last command> first (mitcad#2659); for a focused
    // item only when that command applies to it.
    addSketchRepeat(menu, entries, focus);
    const bool sketchItems =std::any_of(m_selection.begin(), m_selection.end(),
                                         [](const SelectionItem& s) { return isSketchKind(s.kind); });
    if (sketchItems) {
      add(m_registry->action(QStringLiteral("sketch.delete")));
      // Not for a dimension alone (mitcad#5781): Construction would only
      // switch the mode of new geometry, and Fix/Unfix takes no dimension.
      if (!focused || sketchFocusTakes(QStringLiteral("sketch.construction"), focus)) {
        add(m_registry->action(QStringLiteral("sketch.construction")));
        add(m_registry->action(QStringLiteral("sketch.constraint.fix")));
      }
      // Projected geometry into ordinary sketch geometry (mitcad#257).
      if (m_sketch->selectionHasProjected()) {
        add(m_registry->action(QStringLiteral("sketch.convert_projected")));
      }
      // Linked geometry kept where it is, fixed (mitcad#3496); a projection
      // of an assembly linked to its file brought up to date.
      if (m_sketch->selectionHasLinked()) {
        add(m_registry->action(QStringLiteral("sketch.freeze_projection")));
      }
      // Projection Link of Project results (mitcad#3836), checked while
      // the selected geometry follows its source: a choice turns it off or
      // on again.
      if (m_sketch->selectionHasProjectionLink()) {
        const CommandDef* link = m_registry->find(QStringLiteral("sketch.projection_link"));
        auto* toggle = new QAction(themeIcon(link != nullptr ? link->icon : QString()),
                                   link != nullptr ? link->name : tr("Projection Link"), &menu);
        toggle->setCheckable(true);
        toggle->setChecked(m_sketch->selectionProjectionLinked());
        qDebug().noquote() << QStringLiteral("Context menu Projection Link: %1")
                                  .arg(toggle->isChecked() ? QStringLiteral("on") : QStringLiteral("off"));
        connect(toggle, &QAction::triggered, &menu, [this] { trigger(QStringLiteral("sketch.projection_link")); });
        add(toggle);
      }
      // The saved Position a projection is seen in, picked again (mitcad#3705).
      if (m_sketch->selectionHasPositionProjection()) {
        add(m_registry->action(QStringLiteral("sketch.projection_position")));
      }
      if (m_sketch->selectionHasAssemblyLinked()) {
        add(m_registry->action(QStringLiteral("assemble.update_assembly_projections")));
      }
      // Curves of the face's outline the sketch got when it was made bound
      // profiles, or no longer (mitcad#2551).
      if (m_sketch->selectionHasAutomatic()) {
        add(m_registry->action(QStringLiteral("sketch.profile_boundary")));
      }
      // The item's own edits, then the commands that take the selection.
      section();
      // Inactive constraints and dimensions (mitcad#721): Activate applies
      // them where the sketch then solves; active ones can be set aside.
      const QStringList inactive = m_sketch->selectedItems(false);
      const QStringList active = m_sketch->selectedItems(true);
      if (!inactive.isEmpty()) {
        addCall(QStringLiteral("constraint"), tr("Activate"),
                [this, inactive] { m_sketch->setItemsActive(inactive, true); });
      } else if (!active.isEmpty()) {
        addCall(QStringLiteral("constraint"), tr("Deactivate"),
                [this, active] { m_sketch->setItemsActive(active, false); });
      }
      if (m_selection.size() == 1 && m_selection.first().kind == SelectKind::SketchDimension) {
        const QString id = m_selection.first().name;
        addCall(QStringLiteral("dimension"), tr("Edit Dimension"), [this, id] { m_sketch->editDimension(id); });
        // A horizontal or vertical distance keeps its direction; a negative
        // value typed puts its point on the other side (mitcad#5804), so it
        // has no signed or unsigned to switch to.
        const sketch::DimensionData* d = m_sketch->model().dimension(id);
        // Its own tolerance (mitcad#8219); the dialog opens once the menu
        // is gone.
        if (d != nullptr && !d->isDerivedOffset()) {
          addCall(QStringLiteral("dimension"), tr("Tolerance…"), [this, id] {
            QTimer::singleShot(0, this, [this, id] {
              if (m_sketch->model().dimension(id) != nullptr) {
                m_sketch->editDimensionTolerance(id);
              }
            });
          });
        }
        // A radius made a diameter or a diameter a radius in place, driving
        // or driven as it is (mitcad#3213).
        if (d != nullptr && (d->type == QStringLiteral("radius") || d->type == QStringLiteral("diameter"))) {
          const bool diameter = d->type == QStringLiteral("radius");
          addCall(QStringLiteral("dimension"), diameter ? tr("Make Diameter") : tr("Make Radius"),
                  [this, id, diameter] { m_sketch->setDimensionDiameter(id, diameter); });
        }
        // A driving dimension made driven, only measuring, or a driven one
        // driving at its measured value (mitcad#2055). Not the label of an
        // offset without a dimension (mitcad#7206).
        if (d != nullptr && !d->isDerivedOffset()) {
          const bool driven = !d->driven;
          addCall(QStringLiteral("dimension"), driven ? tr("Make Driven") : tr("Make Driving"),
                  [this, id, driven] { m_sketch->setDimensionDriven(id, driven); });
        }
        // Its own parameter kept as a user parameter, which the dimension
        // then uses at the same value (mitcad#1535).
        if (const QString own = m_sketch->ownParameter(id); !own.isEmpty()) {
          addCall(QStringLiteral("parameters"), tr("Move %1 to User Parameters").arg(own),
                  [this, id] { m_sketch->keepAsUserParameter(id); });
        }
        // A name given to its parameter taken off: the automatic d<n> back,
        // and the uses follow (mitcad#1577).
        if (const QString named = m_sketch->namedParameter(id); !named.isEmpty()) {
          addCall(QStringLiteral("parameters"), tr("Remove Name %1").arg(named),
                  [this, id] { m_sketch->removeDimensionName(id); });
        }
        // Where Used… (mitcad#3112): the parameters its value refers to and
        // its own, each one's uses in the design, read-only; the selection
        // and the sketch stay as they are.
        if (const ParameterSource* source = parameterSourceOf(this); d != nullptr && source != nullptr) {
          const QStringList used = whereUsedParameters(*source, d->expression, d->parameter);
          if (!used.isEmpty()) {
            addCall(QStringLiteral("parameters"), tr("Where Used…"), [this, used] {
              QTimer::singleShot(0, this, [this, used] { openWhereUsed(m_viewer, used); });
            });
          }
        }
      }
      // A spline right-clicked gets a point there (Insert Point,
      // mitcad#836): a fit point, or a control point that keeps its shape.
      if (m_selection.size() == 1 && m_selection.first().kind == SelectKind::SketchCurve) {
        const QString spline = m_selection.first().name;
        const QPointF clicked = m_viewer->mapFromGlobal(globalPosition);
        // An equation curve's points are its formulas' (mitcad#2237), an
        // airfoil's its values' (mitcad#6184).
        if (m_sketch->splineAt(clicked) == spline && m_sketch->model().equationOf(spline) == nullptr &&
            m_sketch->model().airfoilOf(spline) == nullptr) {
          addCall(QStringLiteral("point"), tr("Insert Point"),
                  [this, spline, clicked] { m_sketch->insertSplinePoint(spline, clicked); });
        }
      }
      // A spline's own point right-clicked leaves the spline, which stays
      // (Remove Point, mitcad#2326); a refusal shows its reason.
      if (m_selection.size() == 1 && m_selection.first().kind == SelectKind::SketchPoint) {
        const QString point = m_selection.first().name;
        const QPointF clicked = m_viewer->mapFromGlobal(globalPosition);
        const QString spline = m_sketch->splineOfPoint(point);
        if (!spline.isEmpty() && m_sketch->entityAt(clicked, sketch::PickPoints) == point) {
          addCall(QStringLiteral("point"), tr("Remove Point"),
                  [this, spline, point] { m_sketch->removeSplinePoint(spline, point); });
        }
      }
      // Texts, patterns, offsets and equal spacings have edit panels (P3,
      // P4, mitcad#221).
      if (m_selection.size() == 1) {
        const QString id = m_selection.first().name;
        const sketch::SketchModel& model = m_sketch->model();
        if (const sketch::ConstraintData* k =
                m_selection.first().kind == SelectKind::SketchConstraint ? model.constraint(id) : nullptr;
            k != nullptr && k->type == QStringLiteral("equal_spacing")) {
          add(m_registry->action(QStringLiteral("sketch.edit_equal_spacing")));
        }
        if (const sketch::TextData* text = model.text(id); text != nullptr) {
          // A QR code has a panel of its own (mitcad#473).
          add(m_registry->action(text->code ? QStringLiteral("sketch.edit_code") : QStringLiteral("sketch.edit_text")));
          // Its outlines as plain curves (mitcad#2163).
          add(m_registry->action(QStringLiteral("sketch.explode_text")));
        }
        if (const sketch::PatternData* pattern = model.patternOf(id); pattern != nullptr) {
          add(m_registry->action(QStringLiteral("sketch.edit_pattern")));
          // Its originals and copies as plain sketch geometry (mitcad#2007).
          addCall(QStringLiteral("circular-pattern"), tr("Free Pattern"),
                  [this, patternId = pattern->id] { m_sketch->freePattern(patternId); });
        }
        if (model.offsetOf(id) != nullptr) {
          add(m_registry->action(QStringLiteral("sketch.edit_offset")));
        }
        // A 3D sketch's Mirror or pattern, on one of its originals or
        // copies (mitcad#5038): its panel, hidden in the UI otherwise,
        // started by its id.
        if (const CommandDef* edit = sketch3dPatternEdit(m_selection.first())) {
          addCall(edit->icon, tr("Edit Pattern"), [this, editId = edit->id] { trigger(editId); });
        }
        // A spline that follows its original pieces (mitcad#4153).
        if (m_selection.first().kind == SelectKind::SketchCurve && model.curveFitOf(id) != nullptr) {
          add(m_registry->action(QStringLiteral("sketch.edit_convert_to_curve")));
        }
        // A spline's points its shape does not need (Simplify Spline,
        // mitcad#5550): not a projection's, not an equation curve's, not an
        // airfoil's.
        if (const sketch::CurveData* spline =
                m_selection.first().kind == SelectKind::SketchCurve ? model.curve(id) : nullptr;
            spline != nullptr && spline->isSpline() && !spline->reference && model.equationOf(id) == nullptr &&
            model.airfoilOf(id) == nullptr) {
          add(m_registry->action(QStringLiteral("sketch.simplify_spline")));
        }
        // A conic's Rho (mitcad#2236).
        if (const sketch::CurveData* curve =
                m_selection.first().kind == SelectKind::SketchCurve ? model.curve(id) : nullptr;
            curve != nullptr && curve->isConic() && !curve->reference) {
          add(m_registry->action(QStringLiteral("sketch.edit_rho")));
        }
        // An equation curve opens with its formulas (mitcad#2237).
        if (m_selection.first().kind == SelectKind::SketchCurve && model.equationOf(id) != nullptr) {
          add(m_registry->action(QStringLiteral("sketch.edit_equation_curve")));
        }
        // An airfoil opens with its values (mitcad#6184).
        if (model.airfoilOf(id) != nullptr) {
          add(m_registry->action(QStringLiteral("sketch.edit_airfoil")));
        }
        // Add Annotation… on the one curve or point, construction geometry
        // too, 2D or 3D (mitcad#5780): a note that explains it, its panel
        // over the sketch, which stays open; the arrow where it was
        // right-clicked.
        const CommandDef* annotate = m_registry->find(QStringLiteral("make.note"));
        if ((m_selection.first().kind == SelectKind::SketchCurve ||
             m_selection.first().kind == SelectKind::SketchPoint) &&
            annotate != nullptr && isAvailable(*annotate)) {
          SelectionItem target = m_selection.first();
          if (target == item && item.at) {
            target.at = item.at;
          }
          addCall(annotate->icon, annotate->name, [this, target] { annotateSketchItem(target); });
          annotateOffered = true;
        }
      }
      addFitting(focus);
      if (focused) {
        menu.addSeparator();
      }
      section();
    } else if (const sketch::TextData* text = m_selection.size() == 1 && m_selection.first().kind == SelectKind::Profile
                                                   ? m_sketch->model().textOfPick(m_selection.first())
                                                   : nullptr;
               text != nullptr) {
      // A region a text's contours bound, inside a letter or its counter
      // (the hole of an 'o'), stands for the text (mitcad#1369): zoomed in,
      // a click there picks the region, not the outline. Edit Text's input
      // takes the region as the text.
      add(m_registry->action(text->code ? QStringLiteral("sketch.edit_code") : QStringLiteral("sketch.edit_text")));
      add(m_registry->action(QStringLiteral("sketch.explode_text")));
      section();
    } else if (!m_selection.isEmpty()) {
      // A profile with projected curves or the face's edges on its
      // boundary converts them (mitcad#2051).
      if (m_sketch->selectionHasProjected()) {
        add(m_registry->action(QStringLiteral("sketch.convert_projected")));
      }
      // The model's faces, edges and vertices go into the sketch: Project,
      // and Intersect (mitcad#736) for faces, edges and bodies.
      for (const char* id : {"sketch.project", "sketch.intersect"}) {
        const CommandDef* reference = m_registry->find(QString::fromLatin1(id));
        const InputDef* input = reference != nullptr ? reference->primarySelection() : nullptr;
        if (input != nullptr && isAvailable(*reference) &&
            std::all_of(m_selection.begin(), m_selection.end(),
                        [input](const SelectionItem& s) { return input->accepts(s); })) {
          add(m_registry->action(reference->id));
        }
      }
      section();
    }
    // The clipboard: Copy, Cut and Paste of sketch geometry (mitcad#788);
    // not of the sketch's axes and origin (mitcad#899). A focused item's
    // menu (mitcad#5781) leaves Paste, the open block's entries and the
    // drawing tools out: of those only Sketch Dimension and Trim apply to a
    // line, none to a dimension.
    const bool copies = std::any_of(m_selection.begin(), m_selection.end(), [](const SelectionItem& s) {
      return (s.kind == SelectKind::SketchCurve || s.kind == SelectKind::SketchPoint) && !sketch::isAxisSelection(s);
    });
    const sketch::BlockInstanceData* instance = copies ? m_sketch->selectedInstance() : nullptr;
    if (copies) {
      add(m_registry->action(QStringLiteral("sketch.cut")));
      add(m_registry->action(QStringLiteral("sketch.copy")));
    }
    if (!focused && m_sketch->canPaste()) {
      add(m_registry->action(QStringLiteral("sketch.paste")));
    }
    // Sketch blocks (mitcad#2110) in a section of their own (mitcad#6569):
    // an instance's block edited in place or the instance exploded; other
    // geometry made a block; the open block finished or cancelled.
    section();
    if (copies) {
      if (instance != nullptr && !instance->open) {
        add(m_registry->action(QStringLiteral("sketch.edit_block")));
        add(m_registry->action(QStringLiteral("sketch.explode_block")));
      } else if (instance == nullptr) {
        add(m_registry->action(QStringLiteral("sketch.create_block")));
      }
    }
    if (!focused && m_sketch->openInstance() != nullptr) {
      add(m_registry->action(QStringLiteral("sketch.finish_block")));
      add(m_registry->action(QStringLiteral("sketch.cancel_block")));
    }
    section();
    if (copies) {
      // The selection as a symbol of the Symbol Library, and a placed one
      // brought up to its library's present form (mitcad#6225).
      add(m_registry->action(QStringLiteral("sketch.export_symbol")));
      if (instance != nullptr && !m_sketch->selectedSymbol().isEmpty()) {
        add(m_registry->action(QStringLiteral("sketch.update_symbol")));
      }
    }
    // The drawing tools.
    section();
    for (const char* id : {"sketch.line", "sketch.rectangle", "sketch.circle", "sketch.dimension", "sketch.trim"}) {
      if (!focused || sketchFocusTakes(QString::fromLatin1(id), focus)) {
        add(m_registry->action(QString::fromLatin1(id)));
      }
    }
    // The whole sketch's entries stay on the general menu (mitcad#5781).
    if (!focused) {
      // The bodies hidden or faded while the sketch is edited (mitcad#3236,
      // GitHub mitcad/Mitcad#970): Hide Bodies or Show Bodies, and Fade
      // Bodies checked while they are faded; after the drawing tools, so
      // that Show Unconstrained stays right before Finish Sketch.
      if (m_sketch->isActive()) {
        syncSketchBodyActions();
        section();
        for (const char* id : {"sketch.toggle_bodies", "sketch.fade_bodies"}) {
          if (QAction* action = m_registry->action(QString::fromLatin1(id))) {
            add(action);
          }
        }
      }
      // The sketch on another plane or face (mitcad#787).
      if (QAction* redefine = m_registry->action(QStringLiteral("sketch.redefine_plane"))) {
        section();
        add(redefine);
      }
      // Linked projections that no longer follow their sources
      // (mitcad#1303): Project Again for those whose sources are there,
      // Clean Up Stale Projections for all of them.
      if (m_sketch->model().projectAgain) {
        add(m_registry->action(QStringLiteral("sketch.project_again")));
      }
      // A whole earlier sketch projected into it (mitcad#4678): Project
      // Sketch Again brings it up to date, or follows another sketch in its
      // place.
      if (!m_sketch->model().projectedSketches().empty()) {
        add(m_registry->action(QStringLiteral("sketch.project_sketch_again")));
      }
      if (m_sketch->model().staleProjections) {
        add(m_registry->action(QStringLiteral("sketch.clean_up_stale_projections")));
      }
      // The curves and points that are not fully constrained selected
      // (mitcad#2026), while there are any; right before it, only the
      // profile curves of them (mitcad#3859), while the sketch has profile
      // curves, so that Show Unconstrained stays right before Finish
      // Sketch.
      if (!m_sketch->model().fullyConstrained()) {
        if (!m_sketch->profileCurves().isEmpty()) {
          add(m_registry->action(QStringLiteral("sketch.show_unconstrained_profile")));
        }
        add(m_registry->action(QStringLiteral("sketch.show_unconstrained")));
      }
      section();
      add(m_registry->action(QStringLiteral("sketch.finish")));
      add(m_registry->action(QStringLiteral("sketch.cancel"))); // mitcad#2225
      add(m_registry->action(QStringLiteral("edit.undo")));
    }
  } else {
    // A face, an edge or a vertex of a body or an occurrence selected whole
    // keeps that selection (mitcad#735): the menu is the body's or the
    // component's, with Move/Copy at its top.
    const auto inSelected = [this](const SelectionItem& picked) {
      if (picked.kind != SelectKind::Face && picked.kind != SelectKind::Edge && picked.kind != SelectKind::Vertex) {
        return false;
      }
      return std::any_of(m_selection.begin(), m_selection.end(), [&picked](const SelectionItem& whole) {
        if (whole.kind == SelectKind::Body) {
          return whole.owner == picked.owner && whole.occurrence == picked.occurrence;
        }
        return whole.kind == SelectKind::Component && !whole.occurrence.isEmpty() &&
               (picked.occurrence == whole.occurrence ||
                picked.occurrence.startsWith(whole.occurrence + QLatin1Char('/')));
      });
    };
    if (item.isValid() && !m_selection.contains(item) && !inSelected(item)) {
      // A right click on something not selected selects it; with Click
      // adds to the selection in the 3D view (mitcad#3242) it joins the
      // selection, so that the menu offers its commands for all of them
      // (a right click never clears).
      Selection next = m_mode == Mode::Idle && viewClickAddsToSelection() ? m_selection : Selection();
      next.append(item);
      setSelection(next);
      selectMs = menuClock.restart();
    } else if (Selection filled = m_selection; fillHitPoint(filled, item)) {
      // The same entity selected before without where it was hit (a
      // Browser pick, a window): the right click's point fills it, so that
      // a Note started from the menu has its arrow there (mitcad#3410). A
      // point it has is kept; a body or component selected whole keeps
      // its selection as it is.
      qDebug().noquote() << QStringLiteral("Right click hit point filled: %1").arg(item.logDescription());
      setSelection(filled);
    }
    // A decal on the face right-clicked (mitcad#2244): the face's pick is
    // its decal's, whose entries come first.
    if (const QString decal = decalUnder(item, globalPosition); !decal.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Context menu decal %1").arg(decal);
      addCall(QStringLiteral("decal"), tr("Edit Decal"), [this, decal] { editDecal(decal); });
      addCall(QStringLiteral("eye-off"), tr("Hide Decal"), [this, decal] {
        runModelCommand({{QStringLiteral("cmd"), QStringLiteral("set_decal_visible")},
                         {QStringLiteral("name"), decal},
                         {QStringLiteral("visible"), false}});
      });
      addCall(QStringLiteral("delete"), tr("Delete Decal"), [this, decal] {
        runModelCommand({{QStringLiteral("cmd"), QStringLiteral("delete_decal")}, {QStringLiteral("name"), decal}});
      });
      menu.addSeparator();
    }
    const std::shared_ptr<void> reads = shareReads(QStringLiteral("context menu"));
    fillModelContextMenu(menu, entries, item);
  }
  // The common entries: the selection, the view, the command search and
  // the histories; not on a focused item's menu (mitcad#5781), which holds
  // what applies to that item alone.
  QAction* recent = nullptr;
  if (!focus.isValid()) {
    // The selection, or a command's active input, inverted (mitcad#2647).
    if (m_mode != Mode::PickPlane) {
      add(m_registry->action(QStringLiteral("edit.invert_selection")));
    }
    // End Cycle while Cycle Bodies runs (mitcad#3251).
    if (!m_session && m_mode == Mode::Idle && m_bodyCycle.isActive()) {
      add(m_registry->action(QStringLiteral("view.end_body_cycle")));
    }
    // The simulation results' display while they are shown (mitcad#6974).
    addSimulationResultEntries(menu, entries);
    menu.addSeparator();
    // The orbit's fixed center (mitcad#1791): at the model point under the
    // click, and cleared while one is set (also over empty space).
    if (const std::optional<gp_Pnt> here = m_viewer->contextMenuPoint(globalPosition)) {
      addCall(QStringLiteral("point"), tr("Set Orbit Center Here"),
              [this, at = *here] { m_viewer->setOrbitCenter(at); });
    }
    if (m_viewer->orbitCenter()) {
      addCall(QStringLiteral("point"), tr("Clear Orbit Center"), [this] { m_viewer->setOrbitCenter(std::nullopt); });
    }
    add(m_registry->action(QStringLiteral("view.fit")));
    add(m_registry->action(QStringLiteral("tools.search")));
    // Beside it, Recent Commands (mitcad#3492), while it can open.
    recent = m_registry->action(QStringLiteral("tools.recent"));
    if (recent != nullptr && recent->isEnabled()) {
      add(recent);
    }
    // Show Warning History while Warnings at cursor is on (mitcad#4510).
    addWarningHistoryEntry(menu, entries, globalPosition);
  }
  // Until the menu shows (mitcad#981): the selection it made, the menu.
  const qint64 menuMs = menuClock.elapsed();
  qDebug().noquote() << QStringLiteral("Context menu timing: select %1 ms, menu %2 ms, total %3 ms")
                            .arg(selectMs)
                            .arg(menuMs)
                            .arg(selectMs + menuMs);
  if (m_mode == Mode::Sketch && !m_session) {
    // The sketch menu's sections as its separators part them (mitcad#6569),
    // for UI tests: "Context menu sections: Delete | Construction || Cut |
    // Copy || Create Block || …". A separator first, last or beside another
    // would show as an empty section.
    QStringList parts{QString()};
    for (const QAction* action : menu.actions()) {
      if (action->isSeparator()) {
        parts.append(QString());
        continue;
      }
      QString& part = parts.last();
      part += (part.isEmpty() ? QString() : QStringLiteral(" | ")) + action->text().remove(QLatin1Char('&'));
    }
    qDebug().noquote() << QStringLiteral("Context menu sections: %1").arg(parts.join(QStringLiteral(" || ")));
  }
  qDebug().noquote() << QStringLiteral("Context menu: %1").arg(entries.join(QStringLiteral(" | ")));
  // The design may close while the menu is open (mitcad#3341): the window
  // may be gone after it, or show the Start page.
  const QPointer<MainWindow> self(this);
  // Repeat and Recent Commands head the sorted menu. Recent Commands
  // remains in its configured place when sorting is off.
  setMenuSortable(&menu, recent);
  execMenu(&menu, globalPosition);
  if (!self || menuReleased(&menu)) {
    return;
  }
  // The print bed face shown while the menu was open (mitcad#731).
  if (m_printBedShown.isValid()) {
    m_printBedShown = SelectionItem();
    // Only the highlights change (mitcad#981); a command the menu started
    // has the view as its own.
    if (m_mode == Mode::Idle) {
      updateIdleHighlights();
    } else {
      updateIdleView();
    }
  }
}

// ---------------------------------------------------------------------------
// Sketch

QString MainWindow::sketchOf(const SelectionItem& item) {
  switch (item.kind) {
  case SelectKind::Profile:
  case SelectKind::SketchCurve:
  case SelectKind::SketchPoint:
  case SelectKind::Sketch:
    return item.owner;
  default:
    return QString();
  }
}

bool MainWindow::sketchMayStart() {
  if (m_mode != Mode::Idle || refuseReadOnly(QStringLiteral("sketch.create"))) {
    return false;
  }
  if (!offerAssemblyModeling(QStringLiteral("sketches"))) {
    return false;
  }
  if (!leaveDrawing()) { // a sketch is drawn in the 3D view (mitcad#707)
    return false;
  }
  // The active component's design policy (mitcad#220): one that takes no
  // sketches says so; nothing is redirected into another component.
  if (const QString refused = refreshSketchSupports(); !refused.isEmpty()) {
    showError(tr("Create Sketch: %1").arg(refused));
    qInfo().noquote() << QStringLiteral("Create Sketch refused: %1").arg(logname::text(refused));
    return false;
  }
  return true;
}

void MainWindow::startSketch() {
  if (!sketchMayStart()) {
    return;
  }
  // On the selected plane or planar face; else the user is asked for one.
  if (m_selection.size() == 1 && isSketchSupport(m_selection.first(), m_sketchSpatial)) {
    if (const QString refused = sketchSupportRefusal(m_selection.first()); !refused.isEmpty()) {
      showError(tr("Create Sketch: %1").arg(refused));
      qInfo().noquote() << QStringLiteral("Create Sketch refused: %1").arg(logname::text(refused));
      return;
    }
    createSketchOnPick(m_selection.first());
    return;
  }
  // A plane or planar face selected with a vertex, an edge or a
  // construction point beside it: the sketch's origin is that point
  // (mitcad#3204). A 2D sketch's only.
  if (!m_sketchSpatial) {
    if (const auto chosen = sketch::supportAndOrigin(m_selection, isSketchPlane)) {
      const SelectionItem plane = m_selection.at(chosen->first);
      const QJsonValue origin = sketch::originRef(m_selection.at(chosen->second));
      if (const QString refused = sketchSupportRefusal(plane); !refused.isEmpty()) {
        showError(tr("Create Sketch: %1").arg(refused));
        qInfo().noquote() << QStringLiteral("Create Sketch refused: %1").arg(logname::text(refused));
        return;
      }
      createSketchOnPick(plane, origin);
      return;
    }
  }
  endAnnotationPick();
  closeFolding(QStringLiteral("a sketch started")); // mitcad#6759
  m_mode = Mode::PickPlane;
  // Create Sketch waiting for its plane is the tool on (mitcad#3253); its
  // end, a sketch or Esc, a guide step's tick reports.
  noteGuideTool(QStringLiteral("ended"));
  m_documentSession->cancelBackgroundEvaluation(QStringLiteral("Create Sketch")); // mitcad#1267
  setSelection({});
  // The origin planes in every design, whatever the Origin folder's light
  // bulb says, for the pick only (mitcad#844): behind the model's faces, so
  // that a face in front of a plane, or one a plane runs through, is the
  // pick, also another component's while one is active; a plane where no
  // face is still is. Put back when the pick ends (updateModeBanner).
  // The origin's own planes are the exception (mitcad#4299): drawn over
  // the bodies, see-through, and taken where they are drawn, also through
  // a face in front (updateModeBanner's setOriginPlanesOver); construction
  // planes keep the rule above.
  m_viewer->setPlanesBehind(true);
  m_viewer->setPlanesByDepth(true);
  inputActivated(kConstructionGeometry);
  updateIdleView();
  updateActions();
  // Faces and planes the policy leaves out are neither picked nor
  // highlighted: say whose they are.
  const QStringList& denied = m_sketchDeniedOwners;
  QString hint = m_sketchCurve.isEmpty()
                     ? tr("Create Sketch: select a plane, a planar face or a cylindrical or conical face (Esc cancels).")
                     : pickPlaneText(); // the curve chosen in the 3D Curves menus (mitcad#7918)
  if (!denied.isEmpty()) {
    hint += tr(" The design policy leaves out the faces and planes of %1.").arg(denied.join(QStringLiteral(", ")));
  }
  showHint(hint);
  qDebug() << "Create Sketch: select a plane";
  qDebug().noquote() << QStringLiteral("Create Sketch: origin planes shown");
  if (!denied.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Create Sketch: policy leaves out %1").arg(denied.join(QStringLiteral(", ")));
  }
  logSketchPicks();
}

bool MainWindow::offerAssemblyModeling(const QString& setting) {
  if (m_snapshot.activeComponent != QStringLiteral("C0")) {
    return true;
  }
  const QJsonObject report = queryObject({{QStringLiteral("query"), QStringLiteral("policy")},
                                          {QStringLiteral("component"), QStringLiteral("C0")}});
  const QJsonObject policy = report.value(QStringLiteral("policy")).toObject();
  if (policy.value(setting).toBool(true) ||
      policy.value(QStringLiteral("preset")).toString() != QStringLiteral("assembly")) {
    return true;
  }
  if (m_mcpRequestActive) {
    showError(tr("Enable assembly-level sketches and machining in Design Policy first."));
    return false;
  }
  QMessageBox box(QMessageBox::Question, tr("Assembly Modeling"),
                  tr("Enable sketches and machining in %1?").arg(documentName()), QMessageBox::Cancel, this);
  box.setInformativeText(tr("These operations belong to this assembly. Linked source designs keep their own geometry."));
  QPushButton* enable = box.addButton(tr("&Enable"), QMessageBox::AcceptRole);
  box.setDefaultButton(QMessageBox::Cancel);
  prepareModal(&box);
  execDialog(&box);
  if (box.clickedButton() != enable) {
    return false;
  }
  return runModelCommand({{QStringLiteral("cmd"), QStringLiteral("set_policy")},
                          {QStringLiteral("component"), QStringLiteral("C0")},
                          {QStringLiteral("policy"), QJsonObject{{QStringLiteral("sketches"), true},
                                                                {QStringLiteral("features"), true}}}});
}

QString MainWindow::refreshSketchSupports() {
  m_sketchDenied.clear();
  m_sketchDeniedOwners.clear();
  const QJsonObject supports = queryObject({{QStringLiteral("query"), QStringLiteral("sketch_supports")}});
  const QJsonObject paths = supports.value(QStringLiteral("denied_paths")).toObject();
  for (auto it = paths.begin(); it != paths.end(); ++it) {
    m_sketchDenied.insert(it.key(), it.value().toString());
  }
  // The owners left out, for the hint: the root only when it has bodies of
  // its own (an assembly's root usually has none).
  for (const QJsonValue& value : supports.value(QStringLiteral("denied")).toArray()) {
    const QJsonObject owner = value.toObject();
    const DocumentSnapshot::Component* component =
        m_snapshot.component(owner.value(QStringLiteral("component")).toString());
    if (component != nullptr && (component->uid != QStringLiteral("C0") || !component->bodies.isEmpty())) {
      m_sketchDeniedOwners << owner.value(QStringLiteral("name")).toString();
    }
  }
  return supports.value(QStringLiteral("sketches")).toString();
}

QString MainWindow::sketchSupportRefusal(const SelectionItem& item) const {
  // The origin planes are the active component's own (another component's,
  // picked at its occurrence, as that occurrence's other planes:
  // mitcad#3322).
  if (item.kind == SelectKind::Plane && kOriginDatums.contains(item.owner) &&
      component_origin::ownOrigin(m_snapshot, item)) {
    return QString();
  }
  const auto denied = m_sketchDenied.constFind(item.occurrence);
  return denied == m_sketchDenied.cend() ? QString() : denied.value();
}

QString MainWindow::makeSketch(const QJsonObject& request, QJsonObject* made) {
  const UndoSteps steps = undoSteps();
  QJsonObject result;
  if (!runCommand(request, &result)) {
    return QString(); // the reason is shown; a plane can still be picked
  }
  const QString uid = result.value(QStringLiteral("uid")).toString();
  // A sketch whose plane cannot be found where it is added is taken back
  // with the reason (mitcad#99): nothing is left half made, nor on Redo
  // (mitcad#6469), and the command can go on with another plane.
  const QString error = featureError(uid);
  if (error.isEmpty()) {
    if (made) {
      *made = result;
    }
    return uid;
  }
  takeBack(steps);
  refreshScene();
  showError(tr("Create Sketch: %1").arg(error));
  qDebug().noquote() << QStringLiteral("Create Sketch taken back: %1").arg(logname::text(error));
  return QString();
}

void MainWindow::createSketch(const QJsonObject& fields) {
  if (m_sketchSpatial) {
    createSpatialSketch(fields); // the kind chosen: 3D (mitcad#1524)
    return;
  }
  QJsonObject request = fields;
  request.insert(QStringLiteral("cmd"), QStringLiteral("sketch.create"));
  // A new sketch opens with the design's +Z up (+Y on a horizontal plane):
  // the model gives it the own frame whose y is that direction, so the
  // screen's horizontal stays the sketch's x (mitcad#692, reference/sketch-geometry.md "An
  // upright sketch frame").
  request.insert(QStringLiteral("upright"), true);
  // On a planar face of a body, the face's outline projected into it
  // (mitcad#2051, Preferences › Sketch); the model gives other planes
  // nothing.
  request.insert(QStringLiteral("project_face"), sketch::projectFaceOnCreate());
  // Its curves construction geometry while Project's saved Geometry Type
  // is Construction (mitcad#4700, GitHub mitcad/Mitcad#1618); left out for
  // Normal, as before.
  if (sketch::projectFaceOnCreate() && sketch::projectAsConstruction()) {
    request.insert(QStringLiteral("project_face_construction"), true);
  }
  QJsonObject result;
  const QString uid = makeSketch(request, &result);
  if (uid.isEmpty()) {
    return;
  }
  m_mode = Mode::Idle;
  enterSketch(uid, false, fields.value(QStringLiteral("occurrence")).toString());
  if (sketch::fitOnCreate()) {
    // Preferences › Sketch › Apply Fit on sketch creation (mitcad#8197).
    fitOpenedSketchLater(uid, QStringLiteral("New sketch"));
  }
  // Create Sketch's wait for its plane is over (mitcad#3253).
  noteGuideTool(QStringLiteral("ended"));
  const gp_Pnt origin = m_sketch->model().frame.origin;
  const QJsonValue plane = fields.value(QStringLiteral("plane"));
  const QString on = plane.isString()
                         ? plane.toString()
                         : QString::fromUtf8(QJsonDocument(plane.toObject()).toJson(QJsonDocument::Compact));
  const QString occurrence = fields.value(QStringLiteral("occurrence")).toString();
  qDebug().noquote() << QStringLiteral("Sketch started on %1%2, origin (%3, %4, %5)")
                            .arg(on, occurrence.isEmpty() ? QString() : QStringLiteral(" in ") + occurrence)
                            .arg(origin.X())
                            .arg(origin.Y())
                            .arg(origin.Z());
  {
    // Its axes, for UI tests (mitcad#5469: on a coordinate system, its X
    // and Y; on its triad's X or Y line, its YZ or XZ plane).
    const geometry::Frame& frame = m_sketch->model().frame;
    const auto xyz = [](const gp_Dir& v) {
      QStringList parts;
      for (const double c : {v.X(), v.Y(), v.Z()}) {
        parts << QString::number(std::abs(c) < 1e-9 ? 0.0 : c, 'g', 6);
      }
      return QStringLiteral("(%1)").arg(parts.join(QStringLiteral(", ")));
    };
    qDebug().noquote() << QStringLiteral("Sketch frame x %1, y %2, normal %3")
                              .arg(xyz(frame.x_axis), xyz(frame.y_axis), xyz(frame.normal()));
  }
  // The outline's curves, then its points (the model lists them as it
  // made them).
  QStringList projected;
  QStringList points;
  for (const QJsonValue& entity : result.value(QStringLiteral("projected")).toArray()) {
    (entity.toString().startsWith(QLatin1Char('p')) ? points : projected) << entity.toString();
  }
  projected << points;
  if (!projected.isEmpty()) {
    // "…: c1, c2, c3, c4, p1, … as construction geometry" (mitcad#4700).
    qDebug().noquote() << QStringLiteral("Sketch %1 starts with the face's outline: %2%3")
                              .arg(m_sketch->model().name, projected.join(QStringLiteral(", ")),
                                   request.contains(QStringLiteral("project_face_construction"))
                                       ? QStringLiteral(" as construction geometry")
                                       : QString());
  }
  for (const QJsonValue& warning : result.value(QStringLiteral("warnings")).toArray()) {
    qDebug().noquote() << QStringLiteral("Create Sketch: %1").arg(logname::text(warning.toString()));
  }
  // The component it went into: the active one (mitcad#220).
  const QJsonObject components = queryObject({{QStringLiteral("query"), QStringLiteral("components")}});
  const QString active = components.value(QStringLiteral("active")).toString();
  for (const QJsonValue& value : components.value(QStringLiteral("components")).toArray()) {
    if (value.toObject().value(QStringLiteral("uid")).toString() == active) {
      qDebug().noquote() << QStringLiteral("Sketch %1 is in %2")
                                .arg(m_sketch->model().name, value.toObject().value(QStringLiteral("name")).toString());
    }
  }
}

void MainWindow::startSketchAtFaceCenter() {
  if (m_mode != Mode::Idle || refuseReadOnly(QStringLiteral("sketch.create_at_face_center"))) {
    return;
  }
  if (m_selection.size() != 1 || m_selection.first().kind != SelectKind::Face ||
      !isSketchPlane(m_selection.first())) {
    showError(tr("Create Sketch at Face Center: select one planar face first."));
    return;
  }
  if (!offerAssemblyModeling(QStringLiteral("sketches"))) {
    return;
  }
  if (!leaveDrawing()) { // a sketch is drawn in the 3D view (mitcad#707)
    return;
  }
  if (const QString refused = refreshSketchSupports(); !refused.isEmpty()) {
    showError(tr("Create Sketch: %1").arg(refused));
    qInfo().noquote() << QStringLiteral("Create Sketch refused: %1").arg(logname::text(refused));
    return;
  }
  const SelectionItem face = m_selection.first();
  if (const QString refused = sketchSupportRefusal(face); !refused.isEmpty()) {
    showError(tr("Create Sketch: %1").arg(refused));
    qInfo().noquote() << QStringLiteral("Create Sketch refused: %1").arg(logname::text(refused));
    return;
  }
  setSketchKind(false);
  createSketchOnPick(face, sketch::faceCenterOrigin());
}

void MainWindow::createSketchOnPick(SelectionItem item, const QJsonValue& origin) {
  // A tutorial's guide step on another plane holds the pick back
  // (mitcad#2440): the plane can still be picked.
  if (!guideAllowsPlane(item)) {
    return;
  }
  // Another component's face or plane: activate that component first?
  // (mitcad#960, MainWindowActivate.cpp)
  if (askToActivatePicked(item, sketchSupportRefusal(item), QStringLiteral("sketch"))) {
    // What the newly active component's sketches may lie on.
    refreshSketchSupports();
  }
  QJsonObject fields = sketchPlaneFields(item);
  // A cylindrical or conical face (mitcad#1768): the sketch in its
  // developed coordinates, its origin where the face was clicked.
  if (!m_sketchSpatial && mitcad::sketch::isDevelopedFace(item)) {
    fields.insert(QStringLiteral("plane"),
                  mitcad::sketch::developedPlane(item, [this](const QJsonObject& request) { return query(request); }));
  } else if (!m_sketchSpatial && !origin.isNull() && !origin.isUndefined()) {
    // The origin chosen on the plane (mitcad#3204): a 2D sketch's on a
    // plane or planar face.
    fields.insert(QStringLiteral("origin"), origin);
    qDebug().noquote() << QStringLiteral("Create Sketch origin %1")
                              .arg(origin.isString() ? origin.toString()
                                                     : QString::fromUtf8(QJsonDocument(origin.toObject())
                                                                             .toJson(QJsonDocument::Compact)));
  }
  // A coordinate system's triad line (mitcad#5469): its X line gives the
  // frame's YZ plane (the sketch's x along the frame's Y, y along Z), its
  // Y line the XZ plane (x along X, y along Z, seen from -Y as the
  // origin's XZ is), stored as the sketch's own frame on the frame's
  // plane, so it follows the coordinate system. Its Z line and its
  // Browser row give the frame itself, its XY.
  if (!m_sketchSpatial && item.kind == SelectKind::Plane && (item.frameAxis == 0 || item.frameAxis == 1)) {
    const DocumentSnapshot::Feature* feature = m_snapshot.feature(item.owner);
    if (feature != nullptr && feature->type == QStringLiteral("coordinate_system")) {
      const bool yz = item.frameAxis == 0;
      fields.insert(QStringLiteral("frame"),
                    QJsonObject{{QStringLiteral("origin"), QJsonArray{0.0, 0.0, 0.0}},
                                {QStringLiteral("x_axis"), yz ? QJsonArray{0.0, 1.0, 0.0} : QJsonArray{1.0, 0.0, 0.0}},
                                {QStringLiteral("y_axis"), QJsonArray{0.0, 0.0, 1.0}}});
      qDebug().noquote() << QStringLiteral("Create Sketch on the %1 plane of %2")
                                .arg(yz ? QStringLiteral("YZ") : QStringLiteral("XZ"), item.owner);
    }
  }
  createSketch(fields);
  // The sketch made on it completes a guide step on that plane (mitcad#2440).
  if (m_mode == Mode::Sketch && m_guide != nullptr && m_guide->active()) {
    QString shown;
    m_guide->planeMade(guidePlaneNames(item, &shown));
  }
  drawSketchCurve(); // the curve chosen in the 3D Curves menus (mitcad#7918)
}

QString MainWindow::featureError(const QString& uid) const {
  const QJsonObject timeline = query({{QStringLiteral("query"), QStringLiteral("timeline")}}).toObject();
  for (const QJsonValue& value : timeline.value(QStringLiteral("features")).toArray()) {
    const QJsonObject feature = value.toObject();
    if (feature.value(QStringLiteral("uid")).toString() == uid &&
        feature.value(QStringLiteral("status")).toString() == QStringLiteral("error")) {
      // In plain words, as its error notice gives it (mitcad#1612); the
      // model's `error` keeps the names for agents.
      for (const QJsonValue& notice : feature.value(QStringLiteral("notices")).toArray()) {
        if (notice.toObject().value(QStringLiteral("level")).toString() == QStringLiteral("error")) {
          return notice.toObject().value(QStringLiteral("message")).toString();
        }
      }
      return userText(feature.value(QStringLiteral("error")).toString());
    }
  }
  return QString();
}

void MainWindow::enterSketch(const QString& uid, bool existing, const QString& picked,
                             sketch::PreparedSketch* prepared) {
  ++m_sketchEntries; // an earlier entry's fit no longer applies (mitcad#8197)
  m_sketchExisting = existing;
  m_mcpSketchEdited = false;
  endAnnotationPick();
  closeFolding(QStringLiteral("a sketch opened")); // mitcad#6759
  m_mode = Mode::Sketch;
  updatePlaneNormals(); // a hovered construction plane's goes (mitcad#6564)
  m_documentSession->cancelBackgroundEvaluation(QStringLiteral("a sketch")); // mitcad#1267
  updateModeBanner(); // no plane is waited for (mitcad#474)
  m_selection.clear();
  inputActivated(SelectFilter()); // hides the origin planes
  // With MITCAD_LOG_TIMING, when the entry starts and ends on the clock UI
  // tests read (mitcad#5392): a dense drawing's test splits sketch mode's
  // wait into the clicks before it, the entry and the frames after it.
  if (timingLogged()) {
    qDebug().noquote() << QStringLiteral("Sketch mode enter started at %1 ms since the epoch")
                              .arg(QDateTime::currentMSecsSinceEpoch());
  }
  // Its parts timed (mitcad#5335, with MITCAD_LOG_TIMING): the sketch
  // loaded, the view turned to it and the scene's refresh.
  ScopedTiming enterTiming("sketch mode enter");
  // The sketch read once for its load and the refresh below (mitcad#5335):
  // nothing between them changes the model. A dense drawing's sketch was
  // read, and its tens of thousands of entities parsed, twice.
  std::optional<SketchQueryMemo> sketchQueries(std::in_place, *this);
  std::optional<sketch::LoadedSketch> loaded;
  if (prepared != nullptr && prepared->read) {
    // Read and loaded before sketch mode's state changed (mitcad#6364).
    m_sketchQueries->insert(uid, prepared->answer);
    loaded = std::move(prepared->loaded);
    prepared->read = false;
  }
  // A component's sketch where its occurrence shows it (mitcad#505): the
  // sketch's frame, curves and profiles are placed by it once.
  m_sketchOccurrence = sketchEditOccurrence(uid, picked);
  ScopedTiming loadTiming("sketch mode enter load");
  m_sketch->enter(uid, std::move(loaded));
  loadTiming.finish();
  if (sketchHidesPlanes()) {
    // The origin's and the construction planes' squares left out while the
    // sketch is edited (mitcad#3315), also for Edit Sketch, which comes
    // from no plane pick; leaveSketchMode draws them again.
    showDatums();
  }
  if (m_spaceMouse != nullptr) {
    m_spaceMouse->sketchChanged(); // its rotation starts as the settings say (mitcad#1910, mitcad#4963)
  }
  // Every sketch edit starts with the filter's defaults (mitcad#217).
  m_sketchScope.reset();
  selectionScopeChanged(QStringLiteral("defaults"));
  m_sketchEnterDepth = undoDepth();
  m_sketchEnterRevision = documentRevision();
  m_sketchEscHinted = false;
  m_sketchCreation = existing ? QString() : sketchCreationStep(uid); // mitcad#2225
  m_viewer->setGridPlane(toAx3(m_sketch->model().frame)); // the grid on the sketch plane
  followPointCloudSketchPlane(); // clouds clipped at its plane (mitcad#3533)
  // Not drawn on a cylindrical or conical face (mitcad#1853).
  m_viewer->setGridOnCurvedFace(m_sketch->model().surface.has_value());
  m_ribbon->setSketchMode(true);
  // The palette's Create section chosen again as it opens (mitcad#1027):
  // the Sketch tab's pins first, then the tools started most.
  m_palette->chooseCreateTools(m_ribbon->pins().pins(QStringLiteral("SKETCH")));
  m_commandPages->setCurrentWidget(m_palettePage);
  keepKeyboardInView(m_palette); // mitcad#6699
  // The view turns once the cards over it are where sketch mode puts them
  // (the Floating layout's command card shows the palette): the sketch's
  // origin is centred in the free area they leave (mitcad#738), and the
  // view does not move again under the user afterwards. A sketch on a face
  // keeps the face in view (mitcad#772). With Preferences › Sketch › Look
  // at the sketch plane when a sketch opens off (mitcad#5163, GitHub
  // mitcad/Mitcad#1687) the view stays as the user had it, unless the plane
  // is seen nearly edge-on; its camera is saved for Finish Sketch either way.
  ScopedTiming viewTiming("sketch mode enter view");
  if (m_floating != nullptr) {
    m_floating->layoutNow();
  }
  m_viewer->beginSketchView(sketchFace(uid), sketch::lookAtOnOpen());
  viewTiming.finish();
  {
    // For UI tests: the sketch's frame in the design and the direction the
    // view looks along (against the frame's normal): where it goes, also
    // while it glides there (mitcad#4293).
    const geometry::Frame& frame = m_sketch->model().frame;
    const gp_Dir normal = frame.normal();
    const CameraState pending = m_viewer->pendingCamera();
    const gp_Dir along(gp_Vec(pending.eye, pending.target));
    const auto xyz = [](double x, double y, double z) {
      const auto number = [](double value) {
        return QString::number(std::abs(value) < 5e-7 ? 0.0 : value, 'f', 6);
      };
      return QStringLiteral("(%1, %2, %3)").arg(number(x), number(y), number(z));
    };
    qDebug().noquote() << QStringLiteral("Sketch frame in the design%1: origin %2, normal %3, x axis %4")
                              .arg(m_sketchOccurrence.isEmpty() ? QString() : QStringLiteral(" (at ") + m_sketchOccurrence + QLatin1Char(')'),
                                   xyz(frame.origin.X(), frame.origin.Y(), frame.origin.Z()),
                                   xyz(normal.X(), normal.Y(), normal.Z()),
                                   xyz(frame.x_axis.X(), frame.x_axis.Y(), frame.x_axis.Z()));
    qDebug().noquote() << QStringLiteral("Sketch view along %1").arg(xyz(along.X(), along.Y(), along.Z()));
  }
  // The refresh shows the sketch as entered: loaded above, from the same
  // read, so not reloaded there (mitcad#5335: the second reload of a dense
  // drawing, its steps' list and palette made again, took 0.4 s).
  m_sketchJustLoaded = true;
  refreshScene();
  m_sketchJustLoaded = false;
  sketchQueries.reset();
  enterTiming.finish();
  if (timingLogged()) {
    qDebug().noquote() << QStringLiteral("Sketch mode enter ended at %1 ms since the epoch")
                              .arg(QDateTime::currentMSecsSinceEpoch());
  }
  showHint(tr("Sketch: %1, %2, %3, %4; %5.")
               .arg(m_registry->shortcutHint(QStringLiteral("sketch.line")),
                    m_registry->shortcutHint(QStringLiteral("sketch.rectangle")),
                    m_registry->shortcutHint(QStringLiteral("sketch.circle")),
                    m_registry->shortcutHint(QStringLiteral("sketch.dimension")),
                    m_registry->shortcutHint(QStringLiteral("sketch.finish"))));
  TestSync::singleShot(300, this, [this] {
    m_ribbon->logLayout();
    m_palette->logLayout();
  });
}

void MainWindow::keyPressEvent(QKeyEvent* event) {
  // A lent design's window (mitcad#3411): a key that reaches it from its
  // tabs changes nothing; the frame's Ctrl+Tab is the frame's.
  if (m_inPlaceBorrower) {
    QMainWindow::keyPressEvent(event);
    return;
  }
  // Even a read-only editor can ignore Delete and propagate it here. Its
  // focus still means text editing, never permission to delete the model.
  bool editing = false;
  for (QWidget* focus = QApplication::focusWidget(); focus; focus = focus->parentWidget()) {
    if (qobject_cast<QLineEdit*>(focus) || qobject_cast<QTextEdit*>(focus) ||
        qobject_cast<QPlainTextEdit*>(focus) || qobject_cast<QAbstractSpinBox*>(focus)) {
      editing = true;
      break;
    }
  }
  // Copy and Paste of components and bodies (mitcad#6585), by the system's
  // keys or a non-Latin layout's at their place (mitcad#5001).
  const bool pasteKey = matchesByPosition(*event, QKeySequence::Paste);
  if (!editing && (pasteKey || matchesByPosition(*event, QKeySequence::Copy)) &&
      clipboardKey(pasteKey, event->isAutoRepeat())) {
    event->accept();
    return;
  }
  bool remove = event->key() == Qt::Key_Delete;
#ifdef Q_OS_MACOS
  remove = remove || event->key() == Qt::Key_Backspace;
#endif
  if (remove && !editing && event->modifiers() == Qt::NoModifier && startPageShown()) {
    // The Start page over the view (mitcad#1313): the design behind it is
    // out of sight, so the key deletes nothing.
    event->accept();
    return;
  }
  if (remove && !editing && event->modifiers() == Qt::NoModifier && m_mode == Mode::Command &&
      m_flexEdit != nullptr && m_flexEdit->inSession() && m_flexEdit->deleteSelectedNode()) {
    // A Flex item's node in hand in its edit session (owner 14.11.2026).
    // Also while the model computes, as the session's clicks and the node's
    // menu: the change goes into the panel, which takes it once the model
    // is idle (CommandSession::changeInputs). The key was lost when it came
    // during the preview's display refinement (mitcad#6235).
    event->accept();
    return;
  }
  if (remove && !editing && event->modifiers() == Qt::NoModifier && m_mode == Mode::Idle && !modelBusy()) {
    // The key that deleted an annotation, held down: nothing more goes.
    if (event->isAutoRepeat() && m_deleteKeyTaken) {
      event->accept();
      return;
    }
    // A Flex item's node in hand before the selection (mitcad#1713), and so
    // the active annotation (mitcad#6677).
    m_deleteKeyTaken = false;
    if (m_flexEdit == nullptr || !m_flexEdit->deleteSelectedNode()) {
      m_deleteKeyTaken = deleteActiveAnnotation();
      if (!m_deleteKeyTaken) {
        m_controller->deleteSelection(m_selection);
      }
    }
    event->accept();
    return;
  }
  QMainWindow::keyPressEvent(event);
}

void MainWindow::editSketch(const QString& uid) {
  if (m_mode != Mode::Idle || refuseReadOnly(QStringLiteral("editing %1").arg(uid)) || !settleHeldParameters()) {
    return;
  }
  const QJsonObject timeline = queryObject({{QStringLiteral("query"), QStringLiteral("timeline")}});
  const QJsonArray features = timeline.value(QStringLiteral("features")).toArray();
  const int marker = timeline.value(QStringLiteral("marker")).toInt();
  int position = -1;
  for (int i = 0; i < features.size(); ++i) {
    if (features[i].toObject().value(QStringLiteral("uid")).toString() == uid) {
      position = i;
    }
  }
  if (position < 0) {
    return;
  }
  // A 2D sketch is read and loaded first (mitcad#6364): what a Cancel in
  // the progress dialog stops with nothing changed. The dialog, shown for a
  // dense sketch or a long read, goes on through the marker's move and the
  // entry.
  const bool spatial =
      features[position].toObject().value(QStringLiteral("type")).toString() == QStringLiteral("spatial_sketch");
  const QString name = featureName(uid);
  const Selection selected = m_selection;
  sketch::PreparedSketch prepared;
  auto batchEnds = qScopeGuard([this, spatial] {
    if (!spatial) {
      endJobBatch();
    }
  });
  if (!spatial) {
    beginJobBatch(tr("Opening %1").arg(name));
    if (!prepareSketch(uid, prepared, marker == position + 1)) {
      noteSketchEntryCancelled(uid, name);
      return;
    }
    if (m_mode != Mode::Idle) {
      return; // something else opened while it was read
    }
  }
  m_sketchRestoreMarker = -1;
  if (marker != position + 1) {
    // The model as the sketch finds it while it is edited. The results of
    // the features rolled back stay held until the timeline rolls forward
    // again (mitcad#4952): leaving an unchanged sketch evaluates none of
    // them, whatever the memory budget, and their bodies keep their meshes.
    // The components stay shown where the assembly has them, also one that
    // only a joint after the sketch places (mitcad#6125), until the
    // timeline rolls forward.
    if (!runCommand({{QStringLiteral("cmd"), QStringLiteral("set_marker")},
                     {QStringLiteral("position"), position + 1},
                     {QStringLiteral("hold_results"), true},
                     {QStringLiteral("hold_placements"), true}})) {
      return;
    }
    m_sketchRestoreMarker = marker;
    // The occurrences as the model has them now, before the sketch is
    // loaded: its frame, dimensions and constraints are placed by them, as
    // the refresh at the end of the entry places its curves (mitcad#6125).
    if (!m_snapshot.occurrences.isEmpty() && refreshSnapshot()) {
      readPlacements();
    }
    // The sketch as the model answers it there: mostly as it was read
    // above, else read again. A Cancel by now takes the marker's move back.
    if (!spatial && (jobBatchCancelled() || !prepareSketch(uid, prepared))) {
      endJobBatch(); // its Cancel would stop the undo too
      m_sketchRestoreMarker = -1;
      runCommand(UndoSteps::dropCommand()); // the marker's move, never the user's: not for Redo
      refreshScene();
      noteSketchEntryCancelled(uid, name);
      return;
    }
  }
  if (spatial) {
    enterSketch3d(uid, true); // mitcad#1524
    qDebug().noquote() << QStringLiteral("Editing 3D sketch %1 (%2)").arg(uid, m_sketch3d->model().name);
    return;
  }
  showSketchEntryProgress(prepared);
  enterSketch(uid, true, QString(), &prepared);
  qDebug().noquote() << QStringLiteral("Editing sketch %1 (%2)").arg(uid, m_sketch->model().name);
  if (jobBatchShown()) {
    batchEnds.dismiss();
    endSketchEntryAtFrame(uid, selected);
  }
  if (sketch::fitOnEdit()) {
    // Preferences › Sketch › Apply Fit on sketch edit (mitcad#3214, GitHub
    // mitcad/Mitcad#793).
    fitOpenedSketchLater(uid, QStringLiteral("Sketch edit"));
  }
}

void MainWindow::fitOpenedSketchLater(const QString& uid, const QString& opened) {
  // Once the sketch is shown and the layout has put the cards where sketch
  // mode wants them, the view is framed as Fit frames it (the isolated
  // bodies, or what is shown), then zoomed by Fit zoom about the fitted
  // centre. The view turned to the sketch by enterSketch was saved first:
  // Finish Sketch puts back the view before the sketch.
  TestSync::singleShot(0, this, [this, uid, opened, entry = m_sketchEntries] {
    if (m_mode != Mode::Sketch || !m_sketch->isActive() || m_sketch->uid() != uid || m_sketchEntries != entry ||
        (m_sketch3d != nullptr && m_sketch3d->isActive())) {
      return; // left (perhaps opened again since), or converted to a 3D sketch, already
    }
    if (m_floating != nullptr) {
      // The Browser's card grows with a new sketch's row, and its rows make
      // room for a scroll bar until it has: settled between two layouts, or
      // the fit took the free area without that strip and the next Fit
      // moved the view.
      m_floating->layoutNow();
      m_controller->browser()->settleRows();
      m_floating->layoutNow();
    }
    fitView();
    const int percent = sketch::fitZoom();
    m_viewer->zoomFitted(percent / 100.0); // makes the pending fit too
    qDebug().noquote() << QStringLiteral("%1: view fitted (zoom %2%)").arg(opened).arg(percent);
  });
}

bool MainWindow::sketchExists(const QString& uid) const {
  const QJsonObject timeline =
      query({{QStringLiteral("query"), QStringLiteral("timeline")}}).toObject();
  const QJsonArray features = timeline.value(QStringLiteral("features")).toArray();
  return std::any_of(features.begin(), features.end(), [&uid](const QJsonValue& feature) {
    return feature.toObject().value(QStringLiteral("uid")).toString() == uid;
  });
}

void MainWindow::leaveSketchMode() {
  // A 3D sketch is seen from every side while it is edited: it is left with
  // the view the user had in it, also one that was a 2D sketch when it was
  // opened (mitcad#1592: that one's top view came back). A 2D sketch puts
  // back the view it was opened from.
  const bool spatial = m_sketch3d != nullptr && m_sketch3d->isActive();
  const bool planesHidden = sketchHidesPlanes();
  setMultipleViewports(false); // the view before them is back (mitcad#7663)
  m_sketch->leave();
  if (m_sketch3d != nullptr) {
    m_sketch3d->leave(); // a 3D sketch's context (mitcad#1524)
  }
  if (m_spaceMouse != nullptr) {
    m_spaceMouse->sketchChanged(); // a toggle in the sketch ends with it (mitcad#1910)
  }
  m_sketchOccurrence.clear();
  m_loggedEditedSketchPlace.clear();
  m_openSketchCurve.clear(); // mitcad#7918
  m_mode = Mode::Idle;
  followPointCloudSketchPlane(); // a sketch-plane clip waits again (mitcad#3533)
  if (planesHidden) {
    // The planes as their light bulbs say again (mitcad#3315): Finish
    // Sketch, Cancel Sketch and Esc all come here.
    showDatums();
  }
  if (spatial) {
    m_viewer->keepCamera();
  } else {
    m_viewer->restoreCamera();
  }
  {
    // For UI tests: the view the sketch was left with.
    const gp_Dir along = m_viewer->viewDirection();
    const auto number = [](double value) { return QString::number(std::abs(value) < 5e-4 ? 0.0 : value, 'f', 3); };
    qDebug().noquote() << QStringLiteral("Sketch left with %1: the view looks along (%2, %3, %4)")
                              .arg(spatial ? QStringLiteral("the 3D sketch's view") : QStringLiteral("the view before it"),
                                   number(along.X()), number(along.Y()), number(along.Z()));
  }
  m_viewer->setGridPlane(gp_Ax3()); // back on XY
  m_viewer->setGridOnCurvedFace(false); // drawn again (mitcad#1853)
  m_ribbon->setSketchMode(false);
  m_commandPages->setCurrentWidget(m_idlePage);
  m_sketchExisting = false;
  m_sketchRestoreMarker = -1;
  m_sketchCreation.clear();
  m_sketchNameTyped.reset(); // mitcad#6699
  if (m_sketchingSession) {
    // The command whose sketch this was comes back once the sketch is left
    // (mitcad#1648: Flange's Edit Profile).
    afterEventWhenReadable(*this, this, [this] { resumeSketchingCommand(); });
  }
}

void MainWindow::showSketchLeft(const QString& uid, const QString& command) {
  // The view the sketch was opened from is back (leaveSketchMode). It can
  // show them elsewhere than in the free area that the command's card
  // leaves: zoomed in, or fitted to the larger free area before the card
  // took its place, under the ribbon, the card or the cube. They are fitted
  // into it then, as Fit would.
  Bnd_Box box;
  const auto add = [&box](const TopoDS_Shape& shape) {
    if (!shape.IsNull()) {
      BRepBndLib::Add(shape, box, false);
    }
  };
  const QString occurrence = placingOccurrence(uid);
  add(itemShape({SelectKind::Sketch, uid, QString(), QString(), occurrence}));
  try {
    const QJsonObject sketch =
        queryObject({{QStringLiteral("query"), QStringLiteral("sketch")}, {QStringLiteral("uid"), uid}});
    const QString body = sketch.value(QStringLiteral("plane")).toObject().value(QStringLiteral("body")).toString();
    if (!body.isEmpty()) {
      // As sketchFace places the face it lies on.
      const QJsonValue link = sketch.value(QStringLiteral("plane_link"));
      add(itemShape({SelectKind::Body, body, QString(), QString(),
                     link.isObject() ? link.toObject().value(QStringLiteral("source")).toString() : occurrence}));
    }
  } catch (const std::exception&) {
    // The sketch alone then.
  }
  if (box.IsVoid()) {
    return;
  }
  if (m_floating != nullptr) {
    m_floating->layoutNow(); // the command's card where it goes
  }
  m_viewer->showInFreeArea(box, QStringLiteral("%1 from the sketch").arg(command));
}

bool MainWindow::finishSketch() {
  if (m_mode != Mode::Sketch) {
    // A drawing sketch in the Design sketch editor on the sheet
    // (mitcad#5845): finished as the drawing's Finish Sketch finishes it,
    // its edit one undo step.
    if (sheetSketchOpen()) {
      m_drawingWorkspace->finishDrawingSketch();
    }
    return true;
  }
  // Either kind of sketch (a 3D one: mitcad#1524) finishes alike.
  const QString uid = editingSketchUid();
  const bool spatial = m_sketch3d != nullptr && m_sketch3d->isActive();
  m_sketch->stopTool();
  if (spatial) {
    m_sketch3d->stopTool(); // what it has pending is not committed (mitcad#1525)
  }
  QString name = editingSketchName();
  const bool empty = editingSketchEmpty();
  // A block edited in a sketch of its own (mitcad#2110) ends with it: the
  // edit is taken (or left, Cancel Block) and the sketch goes. The model
  // answers before the sketch is left (mitcad#6911): refused (a text in the
  // block), the sketch stays open with its block, as one edited in place.
  const sketch::BlockInstanceData* openBlock = spatial ? nullptr : m_sketch->openInstance();
  const bool blockSketch = openBlock != nullptr && openBlock->temporary;
  const QString blockName = blockSketch ? openBlock->name : QString();
  const bool blockCancel = blockSketch && m_sketch->takeBlockCancel();
  const UndoSteps beforeBlockEnd = undoSteps(blockSketch ? undoDepth() : -1);
  int restoreMarker = m_sketchRestoreMarker;
  bool blockEnded = false;
  QStringList blockNotes;
  if (blockSketch) {
    QJsonObject result;
    blockEnded = runCommand({{QStringLiteral("cmd"), QStringLiteral("finish_sketch_block")},
                             {QStringLiteral("cancel"), blockCancel}},
                            &result);
    if (blockEnded) {
      blockNotes = shownTexts(result, QStringLiteral("warnings"), QStringLiteral("warning_messages"));
      // The marker stands where the sketch was. One to be put back after it
      // is a place earlier now that the sketch is gone.
      const int marker = queryObject({{QStringLiteral("query"), QStringLiteral("timeline")}})
                             .value(QStringLiteral("marker"))
                             .toInt();
      if (restoreMarker > marker) {
        --restoreMarker;
      }
    } else if (!windowReadOnly()) {
      // The reason is shown. (In a window that became read-only the sketch
      // is left all the same: nothing is edited there.)
      qInfo().noquote() << QStringLiteral("%1 Block refused: %2 stays open")
                               .arg(blockCancel ? QStringLiteral("Cancel") : QStringLiteral("Finish"), name);
      return false;
    }
  }
  // The name typed in the palette's title row (mitcad#6699), in the edit's
  // one undo step; an empty new sketch goes, whatever its name.
  if (!blockSketch && !(empty && !m_sketchExisting)) {
    if (const QString given = giveSketchName(uid); !given.isEmpty()) {
      name = given;
    }
  }
  // Where it was edited, saved with the design (mitcad#4478): a new sketch
  // with something in it, or one changed in this edit; an unchanged one
  // (Esc) keeps its place and gets no undo step. Merged below into the
  // edit's one step.
  if (!blockSketch && !(empty && !m_sketchExisting) &&
      (!m_sketchExisting || documentRevision() != m_sketchEnterRevision)) {
    keepSketchPlace(uid);
  }
  if (m_sketchRestoreMarker < 0 && !blockSketch) {
    // Every sketch edit is one undo step (mitcad#2225): a new sketch's with
    // its creation. A rolled-back timeline merges below as it rolls
    // forward; a block's own sketch ends with the block's edit.
    mergeSketchSteps(name);
  }
  if (empty && !m_sketchExisting && sketchExists(uid)) {
    // An empty sketch is of no use: take back its creation if that was the
    // last command, else delete it.
    const QJsonObject document =
        query({{QStringLiteral("query"), QStringLiteral("document")}}).toObject();
    const bool lastCommand = document.value(QStringLiteral("undo")).toString() ==
                             QStringLiteral("Add ") + featureName(uid);
    runCommand(lastCommand ? UndoSteps::dropCommand()
                           : QJsonObject{{QStringLiteral("cmd"), QStringLiteral("delete_feature")},
                                         {QStringLiteral("uid"), uid}});
  }
  if (restoreMarker >= 0) {
    // The timeline rolls forward again; the edit is one undo step.
    const QJsonObject document =
        query({{QStringLiteral("query"), QStringLiteral("document")}}).toObject();
    bool rolled = false;
    if (document.value(QStringLiteral("undo_depth")).toInt() == m_sketchEnterDepth &&
        document.value(QStringLiteral("undo")).toString() == QStringLiteral("Move Timeline Marker")) {
      rolled = runCommand(UndoSteps::dropCommand());
    } else if (runCommand({{QStringLiteral("cmd"), QStringLiteral("set_marker")},
                           {QStringLiteral("position"), restoreMarker}})) {
      rolled = true;
      runCommand({{QStringLiteral("cmd"), QStringLiteral("merge_undo")},
                  {QStringLiteral("depth"), m_sketchEnterDepth - 1},
                  // An agent's changes in it say so (mitcad#265).
                  {QStringLiteral("label"), m_mcpSketchEdited ? tr("Edit %1 (agent)").arg(name) : tr("Edit %1").arg(name)},
                  // The edit's tools keep a work step each (mitcad#4790).
                  {QStringLiteral("sketch_steps"), false}});
    }
    if (!rolled && m_lastCancelled) {
      // The features after the sketch were not computed: the sketch stays
      // open, as it was. A block's own sketch comes back with its block.
      if (blockEnded) {
        takeBack(beforeBlockEnd);
      }
      refreshScene();
      showHint(tr("Computation canceled; Finish Sketch computes the features after %1.").arg(name));
      qInfo().noquote() << QStringLiteral("Finish Sketch cancelled: %1 stays open").arg(name);
      return false;
    }
  }
  const bool edited = m_sketchExisting;
  leaveSketchMode();
  if (blockEnded) {
    qDebug().noquote() << QStringLiteral("%1 block %2 in its own sketch")
                              .arg(blockCancel ? QStringLiteral("Cancelled") : QStringLiteral("Finished"), blockName);
  }
  recompute();
  if (!blockNotes.isEmpty()) {
    showHint(tr("Block %1: %2.").arg(blockName, blockNotes.join(QStringLiteral("; "))));
  } else if (blockEnded || !blockSketch) { // else the refusal stays
    showHint(spatial ? tr("3D sketch finished; create another sketch, or edit it again from the timeline.")
                     : sketchFinishedHint(*m_registry));
  }
  qDebug() << "Sketch finished";
  if (edited && volumesLogged()) {
    // What the edit did to the bodies, measured by the model.
    try {
      for (const QJsonValue& value :
           query({{QStringLiteral("query"), QStringLiteral("bodies")}, {QStringLiteral("volumes"), true}})
               .toArray()) {
        const QJsonObject body = value.toObject();
        qDebug().noquote() << QStringLiteral("Body %1 (%2): volume %3 mm3")
                                  .arg(body.value(QStringLiteral("name")).toString(),
                                       body.value(QStringLiteral("uid")).toString())
                                  .arg(body.value(QStringLiteral("volume")).toDouble(), 0, 'f', 3);
      }
    } catch (const std::exception&) {
      // Volumes are only logged.
    }
  }
  return true;
}

qint64 MainWindow::documentRevision() const {
  return query({{QStringLiteral("query"), QStringLiteral("document")}})
      .toObject()
      .value(QStringLiteral("revision"))
      .toInteger(-1);
}

void MainWindow::escapeSketch() {
  if (m_mode != Mode::Sketch) {
    return;
  }
  // Either kind of sketch (a 3D one: mitcad#1524).
  const QString uid = editingSketchUid();
  const QString name = editingSketchName();
  // A name typed in the palette is a change too (mitcad#6699), but not a
  // reason to keep a new sketch with nothing in it.
  const bool named = !openSketchName().toGive().isEmpty() && (m_sketchExisting || !editingSketchEmpty());
  // Undo back to where the sketch was entered gives that revision back, so
  // a change taken back counts as none.
  if (!named && m_sketchEnterRevision >= 0 && documentRevision() == m_sketchEnterRevision) {
    const bool created = !m_sketchExisting;
    qDebug().noquote() << QStringLiteral("Esc: leaving %1, nothing changed in it").arg(name);
    // As Finish Sketch: a new sketch still empty is taken back with it
    // (its creation undone, no undo step left).
    if (finishSketch() && created && !sketchExists(uid)) {
      qDebug().noquote() << QStringLiteral("Esc: %1 taken back, it was new and empty").arg(name);
    }
    return;
  }
  if (m_sketchEscHinted) {
    qDebug().noquote() << QStringLiteral("Esc: %1 changed, it stays open").arg(name);
    return;
  }
  m_sketchEscHinted = true;
  const QList<QKeySequence> undoKeys = m_registry->effectiveShortcuts(QStringLiteral("edit.undo"));
  const QString undoKey =
      undoKeys.isEmpty() ? tr("Undo") : undoKeys.front().toString(QKeySequence::NativeText);
  const QString hint = tr("Finish Sketch (or %1 to undo) to leave the sketch.").arg(undoKey);
  showHint(hint);
  qDebug().noquote() << QStringLiteral("Esc: %1 changed, it stays open; hint: %2").arg(name, logname::text(hint));
}

// ---------------------------------------------------------------------------
// Undo

void MainWindow::undo(bool keepRedo) {
  if (m_mode == Mode::Command && m_session) {
    m_session->undo(); // a session's own undo (CommandDef::undo, mitcad#1713); nothing for others
    return;
  }
  if (m_mode == Mode::Command || m_mode == Mode::PickPlane) {
    return;
  }
  flushNotebook(); // what is written on a page is the last change (mitcad#8137)
  // The last change is a drag that posed components (mitcad#7378). A step
  // dropped (`keepRedo` false) is always one of the design's.
  if (keepRedo && stepPose(true)) {
    return;
  }
  // A title block being edited on a sheet the step takes away is asked about
  // first; kept, nothing is undone (mitcad#6420).
  if (drawingOpen() && !m_drawingWorkspace->beforeHistoryStep(true)) {
    return;
  }
  if (drawingOpen()) {
    m_drawingWorkspace->endDraftCommandForStep(); // a drafting command running (mitcad#6791)
  }
  if (sheetSketchOpen()) {
    // What a tool has half drawn on the sheet goes first, as in a sketch of
    // the design below: no chain stays on a point the undo takes away
    // (mitcad#7294).
    m_sheetSketch->controller().resetTool();
  }
  endAnnotationPick(); // the annotation it waits for may change or go
  if (m_mode == Mode::Sketch) {
    // What a tool has half drawn goes first (a 3D sketch's too: no anchor
    // stays on a point the undo takes away, mitcad#1525).
    m_sketch->resetTool();
    if (m_sketch3d != nullptr) {
      m_sketch3d->clearPending();
    }
    if (undoDepth() <= m_sketchEnterDepth && dropSketchName()) {
      return; // the name typed in the palette goes first (mitcad#6699)
    }
    if (m_sketchRestoreMarker >= 0 && undoDepth() <= m_sketchEnterDepth) {
      // Nothing done in the edited sketch: leave it as it was.
      finishSketch();
      return;
    }
  }
  // What Undo changes is logged like a command's change (MITCAD_LOG_VOLUMES).
  const QJsonObject before = bodyVolumes(*this);
  QJsonObject result;
  // An undone step that changes the active component folds and opens the
  // Browser's rows as an activation does (mitcad#3417): only in this
  // step's refresh.
  if (m_controller != nullptr) {
    m_controller->expectActivation(QString(), QString());
    // A marker the step moves comes into view (mitcad#4538).
    m_controller->timeline()->setMarkerMoveCause(QStringLiteral("undo"));
  }
  const bool undone = runCommand(
      keepRedo ? QJsonObject{{QStringLiteral("cmd"), QStringLiteral("undo")}} : UndoSteps::dropCommand(), &result);
  if (m_drawingWorkspace != nullptr) {
    m_drawingWorkspace->stepDone(undone);
  }
  if (!undone) {
    if (m_controller != nullptr) {
      m_controller->dropActivation();
      m_controller->timeline()->setMarkerMoveCause(QString());
    }
    return;
  }
  qDebug().noquote() << "Undo:" << result.value(QStringLiteral("label")).toString();
  logVolumeChanges(*this, before);
  if (m_mode == Mode::Sketch && !sketchExists(editingSketchUid())) {
    // The active sketch itself was taken back.
    leaveSketchMode();
  } else if (m_mode == Mode::Sketch && undoDepth() < m_sketchEnterDepth) {
    // A step from before the sketch was entered taken back in it: the
    // sketch's own steps start here now, for Finish Sketch's one step and
    // Cancel Sketch (mitcad#2225).
    m_sketchEnterDepth = undoDepth();
    m_sketchCreation.clear();
  }
  // An undone conversion to a 3D sketch: the 2D editor again (mitcad#1544).
  followSketchKind();
  refreshScene();
  if (m_controller != nullptr) {
    m_controller->dropActivation(); // shown, or no switch (mitcad#3417)
    m_controller->timeline()->setMarkerMoveCause(QString());
  }
  // Edit in Place's step undone (mitcad#2321): the linked file keeps the
  // edits it was saved with, offered with Update.
  if (result.value(QStringLiteral("label")).toString().startsWith(QStringLiteral("Edit in Place "))) {
    checkLinkedFiles();
  }
}

void MainWindow::redo() {
  if (m_mode == Mode::Command || m_mode == Mode::PickPlane) {
    return;
  }
  flushNotebook(); // as Undo
  if (stepPose(false)) {
    return; // as Undo (mitcad#7378)
  }
  // As Undo (mitcad#6420): Redo may take the edited sheet away too.
  if (drawingOpen() && !m_drawingWorkspace->beforeHistoryStep(false)) {
    return;
  }
  if (drawingOpen()) {
    m_drawingWorkspace->endDraftCommandForStep(); // as Undo (mitcad#6791)
  }
  endAnnotationPick();
  const QJsonObject before = bodyVolumes(*this);
  QJsonObject result;
  // As Undo (mitcad#3417): a redone switch of the active component folds
  // and opens the Browser's rows.
  if (m_controller != nullptr) {
    m_controller->expectActivation(QString(), QString());
    // As Undo (mitcad#4538): a marker the step moves comes into view.
    m_controller->timeline()->setMarkerMoveCause(QStringLiteral("redo"));
  }
  const bool redone = runCommand({{QStringLiteral("cmd"), QStringLiteral("redo")}}, &result);
  if (m_drawingWorkspace != nullptr) {
    m_drawingWorkspace->stepDone(redone);
  }
  if (!redone) {
    if (m_controller != nullptr) {
      m_controller->dropActivation();
      m_controller->timeline()->setMarkerMoveCause(QString());
    }
    return;
  }
  qDebug().noquote() << "Redo:" << result.value(QStringLiteral("label")).toString();
  logVolumeChanges(*this, before);
  // A redone conversion to a 3D sketch: the 3D editor again (mitcad#1544).
  followSketchKind();
  refreshScene();
  if (m_controller != nullptr) {
    m_controller->dropActivation();
    m_controller->timeline()->setMarkerMoveCause(QString());
  }
}

// Undo and Redo from Edit Parameters (mitcad#3177): its own window, which
// the actions' window shortcuts do not reach, asks for the keys and runs
// the command as the key would here (refused or queued as trigger does).
QList<QKeySequence> MainWindow::commandKeys(const QString& id) const { return m_registry->effectiveShortcuts(id); }

void MainWindow::runCommandByKey(const QString& id) { triggerBy(id, CommandOrigin::Key); }

// ---------------------------------------------------------------------------
// Design files

void MainWindow::closeEvent(QCloseEvent* event) {
  if (m_animation && m_animation->posing) {
    stopAnimation(QStringLiteral("the window closes")); // its frames not asked again (mitcad#7018)
  }
  // The user's session ends (mitcad#5442): nothing is asked.
  if (session_end::ending()) {
    closeForSessionEnd(event);
    return;
  }
  if (modelBusy()) {
    // The job stops first; the window closes when it is back (runJob).
    event->ignore();
    m_closePending = true;
    m_documentSession->cancelJob();
    qDebug() << "Close while computing: cancelling";
    return;
  }
  // The last design's window does not drop an update's download silently
  // (mitcad#1890): MitCad asks whether to keep going (it stays open).
  const bool lastWindow = m_windowManager == nullptr || m_windowManager->windows().size() <= 1;
  if (lastWindow && m_updates != nullptr && !m_updates->mayCloseLastWindow(this)) {
    if (m_windowManager != nullptr) m_windowManager->cancelQuit(this);
    event->ignore();
    return;
  }
  // Keyboard Shortcuts still open with changes (mitcad#7828).
  if (!settleShortcutEdits()) {
    if (m_windowManager != nullptr) m_windowManager->cancelQuit(this);
    event->ignore();
    return;
  }
  // A rolled-back edit is no change to save; also a command set aside under
  // Measure (mitcad#2769).
  cancelCommands();
  m_exportOnSaveAnswer = QJsonObject(); // only of a save asked for here
  // The design's versions sent and its edit lock released (mitcad#89).
  if (maybeSave() && m_locks->quitting()) {
    // The files the last save writes (mitcad#7241): waited for, with Skip.
    finishExportOnSave();
    // A MitCad Cloud design's edit lock is released (mitcad#1957).
    m_cloud->windowClosing();
    // Remote work stops; versions not sent yet go at the next start.
    m_remote->shutDown();
    // Live updates leave the brokers cleanly (mitcad#89).
    m_live->shutDown();
    // A simulation that runs stops, waited for only as long as its stage
    // takes to stop (mitcad#6426).
    stopSimulationWork("the window closes", false);
    event->accept();
    if (m_controller != nullptr) m_controller->closeDependencies(); // mitcad#6964
    closeShortcutEditor();
    if (m_windowManager != nullptr) m_windowManager->windowClosed(this);
  } else {
    if (m_windowManager != nullptr) m_windowManager->cancelQuit(this);
    event->ignore();
  }
}

bool MainWindow::deferForNativeCommand(std::function<void()> action) {
  // Qt feature previews also retain the document after returning to the
  // event loop. New/Open/Close must finish cancelling before maybeSave or
  // document replacement reads that owner.
  if (!m_session || (!m_nativeUi && !modelBusy())) {
    return false;
  }
  if (m_nativeCommandContinuation) {
    return true;
  }
  m_nativeCommandContinuation = connect(m_session, &CommandSession::cancelFinished, this,
      [this, action = std::move(action)](bool succeeded) {
        clearNativeCommandContinuation();
        if (succeeded) { QTimer::singleShot(0, this, action); }
      });
  m_session->cancel();
  return true;
}

void MainWindow::clearNativeCommandContinuation() {
  QObject::disconnect(m_nativeCommandContinuation);
  m_nativeCommandContinuation = {};
#ifdef MITCAD_MACOS_NATIVE_UI
  m_nativeClosingCommand = false;
#endif
}

MainWindow* MainWindow::newDocument(const QString& preset, const std::function<void(MainWindow*)>& made) {
  if (m_windowManager != nullptr) {
    return m_windowManager->newDocument(this, preset, made);
  }
  if (deferForNativeCommand([this, preset, made] { newDocument(preset, made); })) {
    return nullptr;
  }
  if (!maybeSave()) {
    return nullptr;
  }
  if (!installEmptyDocument(QString(), nullptr, preset)) {
    return nullptr;
  }
  m_madeWithNewDesign = true;
  qInfo() << "New document";
  showSketchHint(tr("Create a sketch to start modeling. S searches for commands."));
  if (made) {
    made(this);
  }
  return this;
}

bool MainWindow::emptyUntitledDesign() const {
  // A design opened under a name of its own (a version "housing v1" from
  // Version History or a MitCad link, an import) was opened on purpose,
  // even when it is empty: it is never replaced (mitcad#2455: a link's
  // copy took the place of the empty version 1 the earlier link opened).
  if (modelBusy() || !m_filePath.isEmpty() || !m_documentName.isEmpty() || isModified()) {
    return false;
  }
  const QJsonObject document = queryObject({{QStringLiteral("query"), QStringLiteral("document")}});
  return document.value(QStringLiteral("features")).toInt() == 0 &&
         document.value(QStringLiteral("bodies")).toInt() == 0;
}

bool MainWindow::untitledAndUnchanged() const {
  // isModified reads the title's state while a job computes (mitcad#888).
  return m_noDesign || (m_filePath.isEmpty() && m_documentName.isEmpty() && !isModified());
}

void MainWindow::openFromComputer(bool readOnly, bool asked) {
  if (deferForNativeCommand([this, readOnly, asked] { openFromComputer(readOnly, asked); })) {
    return;
  }
  // Replacing this design (no window manager, or Open in the current
  // window, mitcad#1172) asks about its changes before the file is chosen,
  // as Open always did (`asked`: File › Open… asked before its places);
  // otherwise the design stays open and nothing is asked.
  const bool replacing = m_windowManager == nullptr || GeneralSettings::load().openInCurrentWindow;
  if (!asked && replacing && !maybeSaveBeforeOpen()) {
    return;
  }
  const QString path = dialogOpenFileName(this, tr("Open"), dialogFolder(DialogGroup::Open), openFilter());
  if (path.isEmpty()) {
    return;
  }
  rememberDialogFolder(DialogGroup::Open, path);
  openChosenFile(path, replacing, readOnly);
}

bool MainWindow::maybeSaveBeforeOpen() {
  bool goOn = false;
  // A model error out of the Save (mitcad#4335) stops the open; the design
  // stays as it was, the error in the message band.
  const QPointer<MainWindow> guard = this;
  if (const QString failure = runOpenStep(QStringLiteral("the Save asked before the open"), [&] { goOn = maybeSave(); });
      !failure.isEmpty()) {
    if (guard) {
      showError(failure);
    }
    return false;
  }
  return goOn;
}

void MainWindow::openChosenFile(const QString& path, bool replacing, bool readOnly) {
  const QPointer<MainWindow> guard = this;
  // Busy from the file chosen until the design is shown (mitcad#5211): the
  // wait cursor over the read, the job (its progress dialog gets the
  // arrow) and the UI-thread part after it; released once, also when the
  // open fails or is cancelled, before its failure is said.
  std::optional<WaitCursor> busy(std::in_place, QStringLiteral("open %1").arg(QFileInfo(path).fileName()));
  // Read-only (Open…'s check box): a design without its edit lock. A model
  // error out of it is said (mitcad#4335).
  if (readOnly && fileKind(path) == FileKind::Design) {
    const QString failure = runOpenStep(QStringLiteral("the read-only open of %1").arg(QFileInfo(path).fileName()),
                                        [&] { openReadOnlyFile(path); });
    busy.reset();
    if (!failure.isEmpty() && guard) {
      showError(failure);
    }
    return;
  }
  QString error;
  // The import of the file chosen asks its choices (mitcad#507).
  m_askImportChoices = true;
  bool opened = false;
  // A model error on the way (mitcad#4335: the memory guard of model
  // commands refused one) fails the open as any failure does.
  if (const QString failure = runOpenStep(QStringLiteral("opening %1").arg(QFileInfo(path).fileName()), [&] {
        opened = m_windowManager != nullptr ? m_windowManager->openFile(this, path, error, replacing) != nullptr
                                            : openFile(path, error);
      });
      !failure.isEmpty()) {
    error = failure;
    opened = false;
  }
  busy.reset();
  if (!guard) {
    return;
  }
  m_askImportChoices = false;
  // A .dxf file the reader refuses: Recover offered, the reason with it
  // (mitcad#5229; a .dwg's import says its failure later, and offers it
  // there).
  if (!opened && !error.isEmpty() && fileKind(path) == FileKind::Drawing && offerDraftRecover(path, error)) {
    return;
  }
  if (!opened && !error.isEmpty()) {
    const QString file = QDir::toNativeSeparators(path);
    const QString said = tr("Could not open %1:\n%2");
    const QString message = said.arg(file, error);
    qWarning().noquote() << said.arg(logname::file(file), logname::text(error));
    sheetWarning(this, tr("MitCad"), message);
  }
}

bool MainWindow::loadDesign(const QString& path, QString& error) {
  const bool mcpOpen = m_mcpRequestActive;
  ScopedTiming timing("open"); // reading, recomputing and showing it
  const QString name = QFileInfo(path).fileName();
  // In a project with version history (P12d): a file renamed outside
  // Mitcad takes its display state along first, which reading it reads.
  const std::optional<rust::Box<Project>> project = versionedProject(QFileInfo(path).absoluteFilePath());
  const QString renamedFrom = project ? followRename(**project, QFileInfo(path).absoluteFilePath()) : QString();
  QFile file(path);
  if (!file.open(QIODevice::ReadOnly)) {
    error = file.errorString();
    return false;
  }
  constexpr qint64 maxMcpDocumentBytes = 64 * 1024 * 1024;
  const QByteArray json = mcpOpen ? file.read(maxMcpDocumentBytes + 1) : file.readAll();
  if (file.error() != QFileDevice::NoError) {
    error = file.errorString();
    return false;
  }
  if (mcpOpen && json.size() > maxMcpDocumentBytes) {
    error = tr("The design is too large for MCP (maximum 64 MiB).");
    return false;
  }
  if (!json.isValidUtf8()) {
    error = tr("The file is not UTF-8 text.");
    return false;
  }
  // Linked components follow their files (relative to the design's).
  const QByteArray links = compactJson({{QStringLiteral("cmd"), QStringLiteral("update_links")},
                                        {QStringLiteral("base"), QFileInfo(path).absolutePath()}});
  QJsonArray messages;
  QJsonArray unread; // the linked files not read (mitcad#7827)
  QStringList layersLeftOut; // of linked boards read again (mitcad#3161)
  QJsonObject followed; // what following the links did, for an ordinary open
  int upgraded = 0; // BUILD parts placed again (mitcad#1115)
  QJsonArray touching; // the notices of those that touch there (mitcad#6316)
  FileContent content; // of the file as read, for autosave (P8)
  // A version 3 file's B-rep data comes from its project's store (P12a).
  const QByteArray location = QFileInfo(path).absoluteFilePath().toUtf8();
  // On the worker: parse the file, and for ordinary opens follow its links,
  // before installDocument computes it.
  const DocumentMaker read = [&, mcpOpen](ModelJob& job) {
    job.setStage(tr("Reading %1").arg(name));
    content = fileContentOf(json);
    ScopedTiming loading("open load");
    rust::Box<Document> document = load_document_at(rustStr(json), rustStr(location));
    if (mcpOpen) {
      // Audit the actual parsed bytes before installDocument can evaluate
      // them. MCP opens retain the embedded saved component bodies: a
      // linked child must not run unaudited font-file definitions either.
      document->validate_mcp_features();
    }
    loading.setDetail(QStringLiteral("%1 bytes").arg(json.size()));
    loading.finish();
    job.setStage(tr("Opening %1").arg(name));
    if (!mcpOpen) {
      useResultStore(*document, QFileInfo(path).fileName());
      const AttachedJob attached(*document, job);
      followed = parseObject(document->command(rustStr(links)));
      messages = followed.value(QStringLiteral("messages")).toArray();
      unread = followed.value(QStringLiteral("unread_files")).toArray();
      layersLeftOut = linkedBoardLayersLeftOutLines(followed);
      reportLinkedDesigns(followed, name);
    }
    // Slot connectors and their nuts and screws placed by the first BUILD
    // rule are placed by the current one (mitcad#1115): an undo step, none
    // when there are none. A failure leaves them as they are.
    try {
      const AttachedJob attached(*document, job);
      const QByteArray upgrade = compactJson({{QStringLiteral("cmd"), QStringLiteral("build_upgrade")}});
      const QJsonObject placed = parseObject(document->command(rustStr(upgrade)));
      upgraded = placed.value(QStringLiteral("count")).toInt();
      touching = build::clashNotices(placed);
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("BUILD connectors not placed again: %1").arg(logname::text(errorText(e)));
    }
    // As opened (with refreshed links for ordinary opens): no change to
    // save, but for names of the file that went for the linked designs'
    // (mitcad#7823); a recompute changes no revision (P8). Not marked
    // (logged, mitcad#4281), it opens as changed.
    markOpenedState(*document, followed, name);
    return document;
  };
  if (isVisible()) {
    showHint(tr("Opening %1…").arg(name));
  }
  if (!installDocument(name, QFileInfo(path).absoluteFilePath(), read, error)) {
    if (error.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Opening %1 cancelled").arg(logname::file(name));
      showHint(tr("Opening %1 canceled.").arg(name));
    }
    return false;
  }
  // The linked files it took on opening are not in its file until it is
  // saved, which a design that links this one waits for (mitcad#8096): Save
  // is on. An MCP open follows no link.
  m_openingTookLinks = !followed.value(QStringLiteral("updated")).toArray().isEmpty();
  if (m_openingTookLinks) {
    qInfo().noquote() << QStringLiteral("Opening %1 took changed linked files: Save is on").arg(logname::file(name));
    updateWindowTitle(); // Save's state with it
  }
  // The design is open: a model error in the steps after (mitcad#4335: the
  // memory guard of model commands refused one) is said in the message
  // band, the design kept, instead of ending MitCad.
  if (const QString failure = runOpenStep(QStringLiteral("the steps after opening %1").arg(name), [&] {
        finishLoadDesign(project, renamedFrom, content, messages, unread, layersLeftOut, upgraded, touching, mcpOpen);
      });
      !failure.isEmpty()) {
    showError(failure);
  }
  return true;
}

void MainWindow::finishLoadDesign(const std::optional<rust::Box<Project>>& project, const QString& renamedFrom,
                                  const FileContent& content, const QJsonArray& messages, const QJsonArray& unread,
                                  const QStringList& layersLeftOut,
                                  int upgraded, const QJsonArray& touching, bool mcpOpen) {
  m_autosave->saved(content);
  if (project) {
    // What Save compares the file with (a change outside Mitcad), and a
    // rename to record with the next version.
    rememberVersionBase(**project, m_filePath);
    m_renamedFrom = renamedFrom;
  }
  for (const QJsonValue& message : std::as_const(messages)) {
    qInfo().noquote() << logname::text(agentText(message.toString())); // the agents' detail (mitcad#3920)
  }
  for (const QString& line : std::as_const(layersLeftOut)) {
    qWarning().noquote() << logname::text(line);
  }
  // What the linked files read again did, in the message band
  // (mitcad#1416); an MCP open follows no link, so a changed linked file is
  // offered with Update instead.
  if (mcpOpen) {
    checkLinkedFiles();
  } else {
    showLinkMessages(messages, unread);
  }
  if (upgraded > 0) {
    qInfo().noquote() << QStringLiteral("BUILD connectors placed again by the current rule: %1 part(s)").arg(upgraded);
  }
  qInfo().noquote() << "Opened" << logname::file(m_filePath);
  addRecentFile(m_filePath);
  // Its project (the current one, installDocument) remembers the design
  // opened last: Open Project selects it (mitcad#89).
  if (project && m_project.hasHistory()) {
    try {
      (*project)->command(rustStr(compactJson(
          {{QStringLiteral("cmd"), QStringLiteral("remember_design")}, {QStringLiteral("path"), m_filePath}})));
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Version warning: %1").arg(logname::text(errorText(e)));
    }
  }
  // Its project's remote: its state, and a check for newer versions.
  m_remote->fileOpened(m_filePath);
  // Warn when no component is grounded (mitcad#6027, GitHub
  // mitcad/Mitcad#1858): with the preference on, a design whose root
  // places components, none grounded, is said to be one a drag can move
  // whole. Read from the snapshot the open's scene refresh made; before the
  // newer fields' warning, which then stays the one the band shows last.
  if (warnNoGroundedComponent() && lacksGroundedComponent(m_snapshot.occurrences)) {
    qInfo().noquote() << QStringLiteral("Open warning: no grounded component in %1").arg(m_filePath);
    showWarning(noGroundedComponentMessage());
  }
  // The fasteners the upgrade put into holes where they touch (mitcad#6316):
  // once, as a design saved after it has nothing to place again.
  build::showClashNotices(*this, touching);
  // Fields a newer MitCad wrote, not read (mitcad#1132): said at once.
  warnUnknownFields();
}

bool MainWindow::save() {
  if (m_session && (m_nativeUi || modelBusy())) {
    showHint(tr("Finish the current command before saving."));
    return false;
  }
  if (!flushNotebook()) {
    return false; // what is written on a page goes into the file; it said why not
  }
  if (m_inPlaceHolder) {
    showHint(tr("Use Save Source to save %1, or finish Edit in Place to save the assembly.")
                 .arg(QFileInfo(m_inPlaceFile).fileName()));
    return false;
  }
  // A read-only window (mitcad#89): Save as Copy or as a new version.
  if (const std::optional<bool> readOnlySaved = readOnlySave(false)) {
    return *readOnlySaved;
  }
  if (m_filePath.isEmpty()) {
    // On this computer or to a project (mitcad#2183).
    return saveNewDesign();
  }
  // The project's next part numbers for the parts new since the file was
  // saved, while the project numbers its parts (mitcad#3538).
  assignNewPartNumbers();
  return writeFile(m_filePath);
}

bool MainWindow::saveAs() {
  if (m_session && (m_nativeUi || modelBusy())) {
    showHint(tr("Finish the current command before saving."));
    return false;
  }
  if (!flushNotebook()) {
    return false; // as Save
  }
  // Edit in Place (mitcad#2321): Save writes the linked design's file.
  if (m_inPlaceHolder) {
    showHint(tr("Finish Edit in Place first: Save writes %1.").arg(QFileInfo(m_inPlaceFile).fileName()));
    return false;
  }
  // In a project with versions: the project, folder and name chosen in the
  // project picker (mitcad#176); Another Folder... and a design in no
  // project: the file dialog.
  const std::pair<QString, QString> place = saveAsProjectPlace();
  if (!place.first.isEmpty()) {
    ProjectPickerOptions options;
    options.title = tr("Save in a Project");
    options.text = tr("The project and the folder for %1, and its name there:").arg(documentName());
    options.acceptText = tr("&Save");
    options.otherText = tr("&Another Folder…");
    options.root = place.first;
    options.folder = place.second;
    options.name = m_filePath.isEmpty() ? documentName() : QFileInfo(m_filePath).completeBaseName();
    // Its own file is no clash, unless the window is read-only (a copy).
    options.ownFile = windowReadOnly() ? QString() : m_filePath;
    offerNewFolder(options);
    const std::optional<ProjectPickerResult> picked = pickInProjects(this, options);
    if (!picked) {
      return false;
    }
    if (!picked->other) {
      if (!writeFile(picked->path)) {
        return false;
      }
      showDesignInPanel(picked->path);
      return true;
    }
  }
  return saveAsFile();
}

bool MainWindow::saveAsFile() {
  QFileDialog dialog(this, tr("Save As"), saveAsStartFolder(),
                     tr("MitCad designs (*.%1)").arg(kFileSuffix));
  prepareFileDialog(&dialog);
  dialog.setAcceptMode(QFileDialog::AcceptSave);
  dialog.setDefaultSuffix(kFileSuffix);
  dialog.selectFile(m_filePath.isEmpty() ? documentName() + QLatin1Char('.') + kFileSuffix
                                         : documentName());
  if (execDialog(&dialog) != QDialog::Accepted || dialog.selectedFiles().isEmpty()) {
    return false;
  }
  rememberDialogFolder(DialogGroup::Open, dialog.selectedFiles().constFirst());
  return writeFile(dialog.selectedFiles().constFirst());
}

void MainWindow::noteSaveFailure(const QString& failure) {
  if (m_reports != nullptr) {
    m_reports->noteAction(QStringLiteral("save failed: ") + QString(failure).replace(QLatin1Char('\n'), QLatin1Char(' ')));
  }
}

void MainWindow::showSaveFailure(const QString& path, const QString& reason, const QString& english,
                                 VersionRecord* required) {
  const QString shown = QDir::toNativeSeparators(path);
  const QString failure = tr("Could not save %1:\n%2").arg(shown, reason);
  qWarning().noquote() << logname::text(failure);
  // In English, as the model wrote it, for a report sent after it.
  noteSaveFailure(QStringLiteral("Could not save %1: %2").arg(shown, english));
  if (required != nullptr) {
    required->failure = failure;
  }
  const QString told =
      isModified()
          ? failure + QStringLiteral("\n\n") + tr("Your changes are not saved: use Save As to keep them elsewhere.")
          : failure;
  if (m_mcpRequestActive) {
    showError(told); // the agent's answer; a dialog would only be refused
    return;
  }
  sheetCritical(this, tr("MitCad"), told);
}

bool MainWindow::refuseMissingFolder(const QString& path, VersionRecord* required) {
  const QString folder = QFileInfo(path).absolutePath();
  if (QFileInfo(folder).isDir()) {
    return false;
  }
  const QString shown = QDir::toNativeSeparators(folder);
  showSaveFailure(path, tr("The folder %1 does not exist.").arg(shown),
                  QStringLiteral("The folder %1 does not exist.").arg(shown), required);
  return true;
}

namespace {
// Where a save's time goes (mitcad#7379), each part from the end of the one
// before it.
struct SaveTimes {
  SaveTimes() { m_clock.start(); }
  // The time since the last call, added to `part`.
  void add(qint64& part) {
    const qint64 now = m_clock.elapsed();
    part += now - m_last;
    m_last = now;
  }
  qint64 total() const { return m_clock.elapsed(); }

  qint64 checks = 0;   // the questions and the comparisons before the write
  qint64 syncWait = 0; // a sync that moved the project's branch
  qint64 preview = 0;  // the 3D view drawn as the design's preview
  qint64 write = 0;    // the design's text made and written
  qint64 version = 0;  // the web viewer's page and the version
  qint64 refresh = 0;  // afterSaved, without the results
  qint64 results = 0;  // the computed results stored
  qint64 after = 0;    // the project's state, the lock, the cloud, other tabs

private:
  QElapsedTimer m_clock;
  qint64 m_last = 0;
};
} // namespace

bool MainWindow::writeFile(const QString& path, const QString& description, VersionRecord* required) {
  SaveTimes times;
  if (m_inPlaceHolder) {
    showHint(tr("Finish Edit in Place first: Save writes %1.").arg(QFileInfo(m_inPlaceFile).fileName()));
    return false;
  }
  if (m_nativeUi && m_session) {
    showHint(tr("Finish the current command before saving."));
    if (required != nullptr) {
      required->failure = tr("Finish the current command before saving.");
    }
    return false;
  }
  // Before every question: none of their answers could be carried out. The
  // model looks once more just before it writes.
  if (refuseMissingFolder(path, required)) {
    return false;
  }
  const QString absolute = QFileInfo(path).absoluteFilePath();
  const bool writingSharedSource =
      m_openedAsLinkedSource && !m_filePath.isEmpty() && sameFolderPath(absolute, m_filePath);
  // Stopped by an error (shown here, red): what a caller requiring the
  // version gets as why.
  const auto fail = [this, required](const QString& failure) {
    showError(failure);
    noteSaveFailure(failure);
    if (required != nullptr) {
      required->failure = failure;
    }
    return false;
  };
  // A copy can preserve the user's edits, but cannot satisfy a caller
  // that requires a version of this path before replacing it.
  const auto saveElsewhere = [this, required] {
    const bool copied = saveAs();
    return required == nullptr && copied;
  };
  // Over its own file the window must be the one that edits the design: a
  // read-only window writes there only for Save as New Version (mitcad#89),
  // Save As writes a copy. Any save over a recovered design's original file
  // needs its comparison, including Save with Description and Save as New
  // Version.
  const bool overOwnFile = !m_filePath.isEmpty() && sameFolderPath(absolute, m_filePath);
  OverwriteConsent consent;
  if (overOwnFile) {
    const std::optional<bool> write = settleOwnFile(consent, m_recoveredDigest.has_value(), required);
    if (!write) {
      return false;
    }
    if (!*write) {
      return saveElsewhere();
    }
  }
  // A design a newer MitCad wrote (mitcad#1132): saving over the file it
  // was read from drops the fields this MitCad did not read, so it asks
  // first; Save As writes another file and leaves that one as it is.
  const std::optional<bool> dropFields = askDropUnknownFields(absolute);
  if (!dropFields) {
    return false; // canceled: no failure for a caller requiring a version
  }
  if (!*dropFields) {
    return saveElsewhere();
  }
  // In a project with version history (P12d) Save records a version too:
  // by the author (shown once), after a change made outside Mitcad was
  // dealt with and a rename made outside it recorded.
  QString projectError;
  const std::optional<rust::Box<Project>> project = versionedProject(absolute, &projectError);
  if (!project && absolute == m_filePath &&
      (m_project.hasHistory() || (m_versionBase && m_versionBase->path == absolute))) {
    return fail(tr("Could not check %1 before saving: %2. Save As can keep your design in another file.")
                    .arg(QFileInfo(absolute).fileName(), projectError));
  }
  QString author;
  QStringList paths{absolute};
  QString message = description;
  if (project) {
    // A sync moves the project's branch: Save waits for it (P12 remote).
    times.add(times.checks);
    m_remote->waitForBranch();
    times.add(times.syncWait);
    const std::optional<QString> chosen = versionAuthor(**project);
    if (!chosen) {
      showHint(tr("Save canceled."));
      return false;
    }
    author = *chosen;
    if (absolute == m_filePath && !writingSharedSource) {
      QString conflictFailure;
      const std::optional<bool> write = askVersionConflict(**project, absolute, author, conflictFailure);
      if (!write) {
        if (!conflictFailure.isEmpty()) {
          return fail(conflictFailure);
        }
        showHint(tr("Save canceled."));
        return false;
      }
      if (!*write) {
        return saveElsewhere();
      }
      paths << recordRename(**project, absolute, author);
    }
    if (message.isEmpty()) {
      // The undo steps since the last save, before saving marks it.
      QStringList steps;
      const QJsonObject changes = queryObject({{QStringLiteral("query"), QStringLiteral("changes_since_saved")}});
      for (const QJsonValue& step : changes.value(QStringLiteral("steps")).toArray()) {
        steps << step.toString();
      }
      message = automaticVersionMessage(QFileInfo(absolute).fileName(), steps);
    }
  }
  // Whole or not at all (a temporary file renamed over it); in a project
  // (P12a) version 3, with base features' B-rep data in the project's
  // store, else one file. A save that changes the file stamps the design's
  // statistics: Last Saved, by the user, with this MitCad (mitcad#1088),
  // and with them the file's preview, the 3D view as it is now, which
  // file managers show (mitcad#1539).
  times.add(times.checks);
  const QImage preview = designPreviewImage();
  const QByteArray previewPng = designPreviewPng(preview);
  times.add(times.preview);
  QByteArray previousSource;
  if (writingSharedSource) {
    if (m_locks != nullptr) {
      const LockController::WriteLock lock = m_locks->recheckSourceWrite(absolute);
      if (!lock.allowed || lock.newer) {
        // A newer version saved elsewhere says so (mitcad#4278).
        return fail(!lock.refusal.isEmpty() ? lock.refusal
                    : lock.newer ? tr("Newer versions of the project are on the server: Sync Now takes them, then "
                                      "save %1 again. The pending edits are still open.")
                                       .arg(documentName())
                                 : tr("Could not verify the current version and edit lock of %1.").arg(documentName()));
      }
    }
    const auto current = sourceSaveBase(absolute);
    if (!current || current->digest != m_autosave->baseDigest() ||
        (m_versionBase && m_versionBase->head != current->version)) {
      return fail(tr("%1 changed since it was opened. The pending edits are still open.").arg(documentName()));
    }
    if (m_cloud->holds(absolute)) {
      // Known by its content to MitCad Cloud too, for its save (mitcad#6895).
      const DiskLook look = lookAtDisk(absolute, current->digest, true);
      if (look.state != DiskState::AsKnown) {
        return fail(tr("%1 changed since it was opened. The pending edits are still open.").arg(documentName()));
      }
      consent.goesOver(look, m_autosave->baseSha256());
    }
    if (project) {
      QFile read(absolute);
      if (read.open(QIODevice::ReadOnly)) {
        previousSource = read.readAll();
      }
      if (fileDigest(previousSource) != current->digest) {
        return fail(tr("Could not preserve the current contents of %1.").arg(documentName()));
      }
    }
  }
  // Just before the write, after every question above: still this window's
  // design to write, and without versions to compare with
  // (askVersionConflict) the file still what was opened, last saved or
  // agreed to overwrite (mitcad#5170). A linked source was compared above.
  if (overOwnFile) {
    const bool compares = m_recoveredDigest.has_value() || (!project && !writingSharedSource);
    m_fileWatch->stopReading();
    const std::optional<bool> write = settleOwnFile(consent, compares, required);
    if (!write || !*write) {
      scheduleFileWatch(); // its reading was stopped
      return write ? saveElsewhere() : false;
    }
    m_fileWatch->stopReading(); // one begun while a question was open
  }
  times.add(times.checks);
  std::optional<rust::String> json;
  QString error;
  QString englishError;
  try {
    const Document& document = idleDocument();
    countWorkTime(document); // added to the file's totals (mitcad#6378)
    const auto bytes = rust::Slice<const std::uint8_t>(reinterpret_cast<const std::uint8_t*>(previewPng.constData()),
                                                       static_cast<std::size_t>(previewPng.size()));
    if (m_filePath.isEmpty()) {
      json = document.save_design_stamped(rustStr(path.toUtf8()), "auto", bytes);
    } else {
      json = m_document->save_design_as_stamped(rustStr(m_filePath.toUtf8()), rustStr(path.toUtf8()), "auto", bytes);
    }
  } catch (const std::exception& e) {
    englishError = QString::fromUtf8(e.what());
    error = mitcad::modelMessage(englishError);
  }
  if (!json) {
    showSaveFailure(path, error, englishError, required);
    scheduleFileWatch(); // its reading was stopped
    return false;
  }
  times.add(times.write);
  VersionRecord status;
  if (project) {
    // The project's web viewer (mitcad#423): the design's page and the
    // index go into the same version.
    paths << webViewerOnSave(**project, absolute, author, paths.size() > 1, preview);
    status = recordVersion(**project, absolute, paths, message, author);
    if (writingSharedSource && !status.preserved) {
      const QString writtenDigest = fileDigest(QByteArrayView(json->data(), static_cast<qsizetype>(json->size())));
      return fail(restoreSourceFile(absolute, previousSource, writtenDigest)
                      ? status.failure
                      : tr("Could not restore %1 after its version was refused. %2").arg(documentName(), status.failure));
    }
  }
  if (m_openedAsLinkedSource && !writingSharedSource) {
    m_openedAsLinkedSource = false;
  }
  // The project's file held a saved conversation (a design of a folder
  // made a project, mitcad#3472): the save kept it in a copy outside the
  // project before writing the file without it, and says where.
  const rust::String keptCopy = m_document->take_conversation_copy();
  if (!keptCopy.empty()) {
    const QString kept = QString::fromUtf8(keptCopy.data(), static_cast<qsizetype>(keptCopy.size()));
    qInfo().noquote() << QStringLiteral("Save: the conversation saved in %1 kept as %2")
                             .arg(QDir::toNativeSeparators(absolute), QDir::toNativeSeparators(kept));
    const QString notice = tr("The chat conversation saved in the design file is kept in a copy of the design "
                              "outside the project, %1; the project's file and its versions leave it out.")
                               .arg(QDir::toNativeSeparators(kept));
    status.status = status.status.isEmpty()
                        ? tr("Saved %1. %2").arg(QDir::toNativeSeparators(absolute), notice)
                        : status.status + QLatin1Char(' ') + notice;
  }
  // The first save of a trial version over a design it did not write
  // (mitcad#5973): the design as it was stays beside it, and the message
  // band says so.
  QString beforeTrialNotice;
  const rust::String beforeTrial = m_document->take_before_trial_copy();
  if (!beforeTrial.empty()) {
    const QString kept = QString::fromUtf8(beforeTrial.data(), static_cast<qsizetype>(beforeTrial.size()));
    qInfo().noquote() << QStringLiteral("Save: the design from before the trial kept as %1")
                             .arg(QDir::toNativeSeparators(kept));
    beforeTrialNotice =
        tr("The design as it was before this trial version is kept as %1.").arg(QFileInfo(kept).fileName());
  }
  const QString previousFile = m_filePath;
  times.add(times.version);
  times.results = afterSaved(path, QByteArrayView(json->data(), static_cast<qsizetype>(json->size())), preview,
                             previewPng, status.status, status.problem);
  times.add(times.refresh);
  times.refresh -= times.results;
  if (!beforeTrialNotice.isEmpty() && !status.problem) {
    showNotice(beforeTrialNotice, NoticeLevel::Information);
  }
  if (project) {
    rememberVersionBase(**project, absolute);
    // The version's preview for Version History (P12e).
    if (m_versionBase) {
      saveVersionThumbnail(m_versionBase->file, preview);
    }
  } else {
    m_versionBase.reset();
    m_renamedFrom.clear();
  }
  // Saved into another project, or outside projects: the current project
  // follows the file (mitcad#89).
  followFileProject(absolute);
  updateVersionStatus();
  if (project) {
    // Sent to the project's remote, if it has one (P12 remote).
    m_remote->versionRecorded(absolute);
  }
  // Under another name, the design is that file now, with its own edit
  // lock (Save As, Save as Copy).
  m_locks->designSaved(absolute);
  scheduleFileWatch(); // in or out of a project now (mitcad#5170)
  // A MitCad Cloud project's save is queued and uploaded (mitcad#1957),
  // with the project's picture for the Community (mitcad#2357,
  // cloud/CloudPreview.hpp): the view rendered offscreen here, where its
  // OpenGL context is, as the Start page's previews are taken; its PNG is
  // made and written on a thread.
  QImage cloudPicture;
  if (!m_cloud->previewRoot(absolute).isEmpty() && m_viewer != nullptr && m_viewer->isVisible() && !modelBusy()) {
    cloudPicture = m_viewer->snapshot(QSize(cloudpreview::kWidth, cloudpreview::kHeight), true, false);
  }
  // An update may have replaced the file after it was compared, or put one
  // where it was missing: the save goes on the version it was then
  // (mitcad#6895), or the one the window knew (mitcad#7035).
  m_cloud->designSaved(absolute, cloudPicture, consent.over().sha256);
  // The other tabs that link this design offer to take it (mitcad#1416).
  if (m_windowManager != nullptr) {
    m_windowManager->designSaved(this, absolute);
  }
  times.add(times.after);
  qInfo().noquote() << QStringLiteral("Save times %1 (%2, %3 components): %4 ms: checks %5 ms, sync wait %6 ms, "
                                      "preview %7 ms, write %8 ms, version %9 ms, ")
                               .arg(logname::file(QFileInfo(absolute).fileName()),
                                    project ? QStringLiteral("versioned") : QStringLiteral("standalone"))
                               .arg(m_snapshot.components.size())
                               .arg(times.total())
                               .arg(times.checks)
                               .arg(times.syncWait)
                               .arg(times.preview)
                               .arg(times.write)
                               .arg(times.version) +
                           QStringLiteral("refresh %1 ms, results %2 ms, after %3 ms")
                               .arg(times.refresh)
                               .arg(times.results)
                               .arg(times.after);
  // The folder of its first save, for Follow the initial folder.
  keepInitialFolder(previousFile, absolute);
  // The files the design writes on save (mitcad#7241), in the background.
  exportAfterSave(absolute, previousFile);
  if (required == nullptr) {
    return true;
  }
  if (!project) {
    status.failure = tr("%1 has no version history.").arg(QFileInfo(absolute).fileName());
  }
  *required = status;
  return project && status.preserved;
}

qint64 MainWindow::afterSaved(const QString& path, QByteArrayView content, const QImage& preview,
                              const QByteArray& previewPng, const QString& status, bool problem) {
  const QString previousFolder = m_filePath.isEmpty() ? QString() : QFileInfo(m_filePath).absolutePath();
  const QFileInfo target(path);
  if (target.absoluteFilePath() != m_filePath) {
    rememberDesignFolds(); // Save As: the file it leaves keeps them (mitcad#6572)
  }
  m_filePath = target.absoluteFilePath();
  m_projectDir.clear();
  // Saving from the Start page with no design open shows the empty design
  // under the page as the newly saved file.
  if (m_noDesign) {
    leaveStartPage();
  }
  // The document's state is the file's (P8). The file is written: a
  // refused mark only leaves the window's state as changed, and the status
  // line says so (mitcad#4281).
  const QString notMarked = markSavedState(*m_document, m_filePath);
  m_openingTookLinks = false; // the file has them now (mitcad#8096)
  // Saved into a project, or out of one (Save As): its design policy holds
  // the design from now on (mitcad#4973).
  if (previousFolder != target.absolutePath()) {
    useProjectPolicy(*m_document, m_filePath);
  }
  // Save As can change the recorded link paths. Open Linked Design, Edit
  // in Place and file notifications use the snapshot and the new folder.
  if (previousFolder != target.absolutePath() &&
      std::any_of(m_snapshot.components.cbegin(), m_snapshot.components.cend(),
                  [](const DocumentSnapshot::Component& c) { return c.linked && !c.library; }) &&
      refreshSnapshot()) {
    refreshLinkWatch();
  }
  // Saved, the recovery data of the document goes (P8).
  m_autosave->saved(fileContentOf(content));
  m_recoveredDigest.reset();
  // The body of this design kept as the orientation cube is known by its
  // file from now on, after a restart too (mitcad#6379).
  if (m_viewController != nullptr) {
    m_viewController->followCubeBody();
  }
  updateWindowTitle();
  addRecentFile(m_filePath);
  qInfo().noquote() << "Saved" << logname::file(m_filePath);
  // Its preview for the Start tab and File › Open Recent (mitcad#1258).
  saveDesignPreview(m_filePath, preview, previewPng);
  if (!notMarked.isEmpty()) {
    const QString failure = savedStateFailureText(QDir::toNativeSeparators(m_filePath), notMarked);
    showError(status.isEmpty() ? failure : status + QLatin1Char('\n') + failure);
  } else if (status.isEmpty()) {
    showHint(tr("Saved %1").arg(QDir::toNativeSeparators(m_filePath)));
  } else if (problem) {
    showError(status);
  } else {
    showHint(status);
  }
  // What was computed since it opened, for the next time (P7d).
  QElapsedTimer storing;
  storing.start();
  persistResults(QFileInfo(m_filePath).fileName());
  return storing.elapsed();
}

bool MainWindow::maybeSave() {
  // Edit in Place (mitcad#2321): a tab whose design is edited in place
  // elsewhere gets it back first; the window that edits it asks about the
  // linked design's unsaved edits and ends the mode.
  if (m_inPlaceBorrower) {
    m_inPlaceBorrower->finishEditInPlace();
    if (m_inPlaceBorrower) {
      // Why, with the way to the window that edits it (mitcad#3411).
      showLentNotice(true);
      return false;
    }
  }
  if (!settleInPlaceEdits()) {
    return false;
  }
  // Nor are the edits held on Edit Parameters' Form tab (mitcad#6708).
  if (!settleHeldParameters()) {
    return false;
  }
  // A drawing's title block being edited (mitcad#6418): its changes are not
  // in the design, so neither isModified nor Save knows of them.
  if (!mayDropTitleBlock()) {
    return false;
  }
  // What is written on a page and not saved yet (mitcad#8137).
  if (!flushNotebook()) {
    return false;
  }
  // A read-only window (mitcad#89): only changes kept from editing count.
  if (const std::optional<bool> readOnlySaved = readOnlySave(true)) {
    return *readOnlySaved;
  }
  if (!isModified()) {
    return true;
  }
  // The UI tests count the questions (mitcad#1317: New Design asks once).
  qInfo().noquote() << QStringLiteral("Save question: %1").arg(logname::design(documentName()));
  QMessageBox box(QMessageBox::Warning, tr("MitCad"), tr("Save changes to %1?").arg(documentName()),
                  QMessageBox::Save | QMessageBox::Discard | QMessageBox::Cancel, this);
  box.setInformativeText(tr("Your changes will be lost if you don't save them."));
  // The same words on every platform, with keys for the keyboard.
  box.button(QMessageBox::Save)->setText(tr("&Save"));
  box.button(QMessageBox::Discard)->setText(tr("&Don't Save"));
  box.setDefaultButton(QMessageBox::Save);
  prepareModal(&box);
  switch (execDialog(&box)) {
  case QMessageBox::Save:
    return save();
  case QMessageBox::Discard:
    return true;
  default:
    return false;
  }
}

bool MainWindow::isModified() const {
  // While a job computes the model: as the title last showed it, without
  // reading the document (mitcad#888).
  if (modelBusy()) {
    return isWindowModified();
  }
  // The model compares its revision with the one marked saved (P8), so no
  // design file is made for it.
  const QJsonObject document = query({{QStringLiteral("query"), QStringLiteral("document")}}).toObject();
  // A read-only window has nothing to save of what its opening alone
  // changed (mitcad#7823); it counts again once the window can be edited.
  // What is written on a page and not saved yet counts (mitcad#8137).
  return notebookUnsaved() ||
         (document.value(QStringLiteral("modified")).toBool() && (editedByUser(document) || !windowReadOnly()));
}

bool MainWindow::hasOwnChanges() const {
  if (modelBusy()) {
    return isWindowModified();
  }
  return editedByUser(query({{QStringLiteral("query"), QStringLiteral("document")}}).toObject());
}

QString MainWindow::documentName() const { return m_documentSession->state().shownName(); }

QString MainWindow::fileDialogDirectory() const {
  if (!m_filePath.isEmpty()) {
    return QFileInfo(m_filePath).absolutePath();
  }
  // A new design of a project goes in it (P12d, mitcad#89).
  if (!m_projectDir.isEmpty()) {
    return m_projectDir;
  }
  // The Projects panel's selected folder of the current project (mitcad#145).
  if (const QString folder = projectsPanelFolder(); !folder.isEmpty()) {
    return folder;
  }
  if (m_project.isProject()) {
    return m_project.root;
  }
  return QStandardPaths::writableLocation(QStandardPaths::DocumentsLocation);
}

QString MainWindow::dialogFolder(DialogGroup group) const {
  return dialogStartFolder(group, fileDialogDirectory());
}

// Where an open's time went (mitcad#878), on one line: "Open part.mitcad:
// 2221 ms: read 48 ms, recompute 1653 ms (44 restored, 106 evaluated),
// results stored 0 ms, display meshes 148 ms (4 bodies from the result
// store, 0 meshed, 0 to store after the open), view 362 ms (bodies 120 ms
// (listed 20 ms, drawn 90 ms), profiles 30 ms, sketches 20 ms, datums 2 ms,
// browser 150 ms)": the view's parts as refreshScene timed them
// (mitcad#4561), the bodies' listing from the model and the view's drawing
// of them too (mitcad#4664). The total
// runs from the open's start to the window refreshed; what the parts leave
// of it is the job's start, the root's activation and the previous
// design's edit lock. The display meshes' time holds their store write
// only when it is made in the job (MITCAD_DISPLAY_MESH_WRITER=0); else the
// writer's own line says how long storing them took after the open
// (mitcad#880). Bodies meshed while the recompute went on (mitcad#881)
// are counted apart, "..., 0 meshed, 20 meshed during the recompute in
// 9000 ms, 300 ms of it after the recompute, ...": the meshing's time
// beside the recompute is the first less the second; the second ran beside
// the open's own meshing, within the display meshes' time.
static void logOpenTimes(const QString& label, qint64 totalMs, qint64 readMs, double recomputeMs,
                         const QJsonObject& recomputed, const QJsonObject& persisted, const DisplayMeshing& meshing,
                         qint64 viewMs, const QString& viewParts) {
  qInfo().noquote() << QStringLiteral("Open %1: %2 ms: read %3 ms, recompute %4 ms (%5 restored, %6 evaluated), "
                                      "results stored %7 ms, display meshes %8 ms (%9 bodies from the result "
                                      "store, %10 meshed, %13 meshed during the recompute in %14 ms, %15 ms of it "
                                      "after the recompute, %12 to store after the open), view %11 ms (%16)")
                           .arg(label)
                           .arg(totalMs)
                           .arg(readMs)
                           .arg(recomputeMs, 0, 'f', 0)
                           .arg(std::max(0, recomputed.value(QStringLiteral("restored")).toInt()))
                           .arg(recomputed.value(QStringLiteral("recomputed")).toInt())
                           .arg(persisted.value(QStringLiteral("ms")).toDouble(), 0, 'f', 0)
                           .arg(meshing.milliseconds)
                           .arg(static_cast<qulonglong>(meshing.restored))
                           .arg(static_cast<qulonglong>(meshing.bodies))
                           .arg(viewMs)
                           .arg(static_cast<qulonglong>(meshing.deferred))
                           .arg(static_cast<qulonglong>(meshing.during))
                           .arg(meshing.duringMilliseconds)
                           .arg(meshing.duringAfterMilliseconds)
                           .arg(viewParts);
}

bool MainWindow::installDocument(const QString& label, const QString& path, const DocumentMaker& make,
                                 QString& error, const QString& handedOver) {
  // Edit in Place (mitcad#2321): the holder's design waits for Finish, and
  // a lent design for its holder's Finish; neither is replaced meanwhile.
  if (m_inPlaceHolder || m_inPlaceBorrower) {
    error = m_inPlaceBorrower ? lentReason() : tr("Finish Edit in Place first.");
    return false;
  }
  // Busy until the design is shown (mitcad#5211): the wait cursor stays
  // over the UI-thread part after the job (the edit lock, the scene, the
  // Browser, the first fit), where no job's wait holds it; the job's
  // progress dialog gets the arrow while it shows. Joined to the open's
  // guard where one holds (Open…, the window manager, openFile); its own
  // for a recovery, a version, an import, a link or a lock handover.
  // Released once at the return, also on a failure or a cancel.
  const WaitCursor busy(QStringLiteral("open %1").arg(label), WaitCursor::Nesting::Join);
  std::optional<rust::Box<Document>> made;
  QJsonObject recomputed;
  QJsonObject persisted;
  DisplayMeshing meshing;
  double milliseconds = 0.0;
  QString previousActive; // the component the file had active (mitcad#426)
  QString activateError;
  // The component a design read from a file keeps active (mitcad#1678),
  // and why it could not, should it be the root after all.
  QString keptActive;
  QString keptError;
  // A new design keeps the component it has active: New Design in a
  // project (mitcad#844) and an empty design (mitcad#898).
  const bool newDesign = m_openingNewDesign;
  // An import opens with its root active (mitcad#426).
  const bool imported = m_openingImport;
  // The result store (P7d): costly features come from it, and what was
  // costly to compute goes to it.
  const QByteArray store = resultStoreDirectory().toUtf8();
  const QByteArray buildId = resultStoreBuildId().toUtf8();
  const QByteArray storeLabel = label.toUtf8();
  const QByteArray handOff = handedOver.toUtf8();
  const double minMs = resultStoreMinMs();
  const auto memoryMb = static_cast<std::uint64_t>(m_documentSession->memoryCacheMegabytes());
  // Display meshes stored after the open (mitcad#880) count toward the
  // store's size too: the writer's thread starts the clean-up.
  DisplayMeshWrites* const writes = displayMeshWrites();
  if (writes != nullptr) {
    writes->setReporter([](const DisplayMeshWriteReport& report) {
      if (report.stored > 0) {
        collectResultStoreGarbage();
      }
    });
  }
  // Where an open's time goes (mitcad#878): the summary line below, and
  // the first frame after it.
  QElapsedTimer opening;
  opening.start();
  qint64 readMs = 0;
  try {
    const bool done = runJob(label, tr("Opening %1").arg(label), [&](ModelJob& job) {
      QElapsedTimer reading;
      reading.start();
      // A command of the open that the memory guard refuses says so
      // (mitcad#7468), also as an imported file's design is computed: the
      // import itself keeps its words.
      const OpeningDesign ofOpen;
      rust::Box<Document> document = make(job);
      readMs = reading.elapsed();
      // A new design shows its origin (mitcad#1683), also one a project or
      // an agent made as a file; no undo step, not modified.
      if (newDesign) {
        showNewDesignOrigin(*document);
      }
      // A design read from a file (an open, a recovered document, a version)
      // opens with the component it was saved with active (mitcad#1678), so
      // that a component the user worked in stays active and its first
      // sketch on a face asks nothing (mitcad#960); a component it can no
      // longer be (linked since) gives way to the root. An import opens
      // with its root active (mitcad#426). A new design keeps its
      // Component1 active, as the untitled design at the start does: one of
      // a project (mitcad#844) and an empty one (mitcad#898). None is an
      // undo step or a new revision, so the document is not modified.
      const auto activateOnOpening = [&document](const QString& component) {
        return parseObject(document->command(rustStr(
                               compactJson({{QStringLiteral("cmd"), QStringLiteral("activate_component")},
                                            {QStringLiteral("component"), component},
                                            {QStringLiteral("opening"), true}}))))
            .value(QStringLiteral("previous"))
            .toString();
      };
      try {
        if (imported) {
          previousActive = activateOnOpening(QStringLiteral("C0"));
        } else if (!newDesign) {
          const QByteArray componentsQuery =
              compactJson({{QStringLiteral("query"), QStringLiteral("components")}});
          const QString stored =
              parseObject(document->query(rustStr(componentsQuery))).value(QStringLiteral("active")).toString();
          if (!stored.isEmpty() && stored != QStringLiteral("C0")) {
            try {
              activateOnOpening(stored);
              keptActive = stored;
            } catch (const std::exception& e) {
              keptError = errorText(e);
              previousActive = activateOnOpening(QStringLiteral("C0"));
            }
          }
        }
      } catch (const std::exception& e) {
        activateError = errorText(e);
      }
      // An import's results come from the store its process handed them
      // over in (mitcad#413); the user's store is the document's after.
      document->set_result_store(rustStr(handOff.isEmpty() ? store : handOff), rustStr(buildId),
                                 rustStr(storeLabel));
      // For the linked designs read later (Update Link, mitcad#6131).
      document->set_linked_min_ms(minMs);
      document->set_memory_cache_budget(memoryMb);
      // The bodies no later feature changes are meshed while the
      // recompute goes on (mitcad#881); stopped, should the open fail.
      const std::unique_ptr<RecomputeMeshing> during = RecomputeMeshing::start(*document, job);
      {
        const AttachedJob attached(*document, job);
        QElapsedTimer timer;
        timer.start();
        recomputed = parseObject(document->command(rustStr(compactJson(
            {{QStringLiteral("cmd"), QStringLiteral("recompute")}}))));
        milliseconds = static_cast<double>(timer.nsecsElapsed()) / 1.0e6;
        // Its Flat Patterns too, which its first refresh reads (mitcad#6624).
        document->keep_flat_patterns();
      }
      if (!handOff.isEmpty()) {
        document->set_result_store(rustStr(store), rustStr(buildId), rustStr(storeLabel));
      }
      if (!store.isEmpty() && recomputed.value(QStringLiteral("recomputed")).toInt() > 0) {
        job.setStage(tr("Saving results of %1").arg(label));
        persisted = parseObject(document->persist_results(minMs));
      }
      // The view's meshes, here rather than on the UI thread (mitcad#398):
      // those the result store keeps for the bodies' shapes taken from it,
      // the others made and kept there (mitcad#858) after the open, by
      // the writer's thread (mitcad#880); those meshed during the
      // recompute first take theirs (mitcad#881).
      meshing = meshOpenedForDisplay(*document, job, !store.isEmpty(), writes, label, during.get());
      made.emplace(std::move(document));
    });
    if (!done) {
      error.clear();
      return false;
    }
  } catch (const std::exception& e) {
    error = errorText(e);
    return false;
  }
  logDisplayMeshing(meshing, label);
  // Another design: the old one's versions are sent and its edit lock
  // released first (mitcad#89); a sync that needs a choice may keep it.
  const bool readOnlyOpen = m_openingReadOnly;
  if (!m_locks->designClosing(path, readOnlyOpen)) {
    error.clear();
    return false;
  }
  // From here until the design is shown, the event loop turns without the
  // user's input wherever this part has run for a while, at points where
  // its state is whole (mitcad#5372, BusyTurns.hpp): between the scene's
  // parts, after each body drawn, between the Browser's tree and its
  // timeline. A large design's scene took seconds, and Windows greyed the
  // window ("Not Responding") after 5 s. Meanwhile no job starts, the
  // view draws no frame and makes no fit before the open's own, and the
  // input waits for the design shown; the wait cursor above stays.
  std::optional<BusyTurns::Scope> turns(std::in_place, QStringLiteral("open %1").arg(label));
  // A menu open on the old design (its Browser's row, say) closes with it
  // (mitcad#6568): its entries are for rows that go. The window stays.
  releaseMenusOf(this, QStringLiteral("its design closed"), false);
  // The new document is this thread's now; the old one goes, and with it
  // any command or sketch on it, and its recovery data (P8).
  resetCommandState();
  // And a simulation that runs on it, stopped and its end handled while it
  // is still the window's design (mitcad#6426).
  stopSimulationWork("its design closed");
  // The same file read again (Revert, a newer version): what the design's
  // session has added to the totals in the file is not added once more
  // (mitcad#6378).
  const bool sameDesign = !path.isEmpty() && !m_filePath.isEmpty() && sameFolderPath(path, m_filePath);
  if (sameDesign) {
    (*made)->continue_session(*m_document);
  }
  m_document = std::move(*made);
  if (!sameDesign) {
    beginWorkTime();
  }
  // A new document is told its file name at the next title update
  // (mitcad#6006).
  m_fileNameSent.clear();
  // The old design's linked edits made in place were asked about
  // (maybeSave, mitcad#2321).
  m_inPlaceKept.reset();
  m_inPlaceKeptBase = {};
  m_openedAsLinkedSource = false;
  m_openingTookLinks = false;
  clearDesignMessages(); // the old design's (mitcad#1174)
  m_measureHistory.clear(); // the old design's measurements (mitcad#648)
  m_measurementKept = false; // and a Keep of its (mitcad#649)
  // How the old design's construction planes and axes were drawn: the new
  // one's are logged afresh, also when the same design is opened again
  // (mitcad#4768: Keep Screen Size after a save and reopen).
  m_loggedDrawn.clear();
  if (m_controller != nullptr) {
    m_controller->forgetVisibilityInversion(); // its Invert Visibility (mitcad#3857)
  }
  m_mcpDocumentId = QUuid::createUuid().toString(QUuid::WithoutBraces);
  // A tutorial's pane reads only its own design (mitcad#2615).
  tutorialDesignInstalled(path);
  m_autosave->replaced();
  // The old design's point data, if it was a full import never saved
  // (mitcad#3434): its autosave is gone now, so nothing keeps it.
  sweepPointData(false);
  m_recoveredDigest.reset();
  // The design that goes keeps its own panel arrangement and tab color
  // where it is a saved one (mitcad#3634).
  const QString previousPath = m_filePath;
  if (previousPath.isEmpty() || designSettingsKey(previousPath) != designSettingsKey(path)) {
    rememberDesignPanelLayout();
  }
  rememberDesignFolds(); // the same file read again gets them back too (mitcad#6572)
  m_filePath = path;
  m_documentName.clear();
  m_proposed = {};
  m_newDesignFileDue = false; // until beginNewDesign says it is a new one
  // Another design: not one New Design made, until New Design says so
  // (mitcad#6295).
  m_madeWithNewDesign = false;
  // Another design: no Start page place offered for its first save until
  // New Design or the page gives it one (mitcad#5750).
  m_newWorkPlace = {};
  // Another design: no imported file of its own until an import that
  // opened it says so (mitcad#4670).
  m_importedFrom.clear();
  m_importedFiles = {};
  m_versionBase.reset();
  m_renamedFrom.clear();
  m_projectDir.clear();
  m_changeNoted = false;
  if (!path.isEmpty()) {
    // A design's file (opened, recovered): its project is the current one
    // (mitcad#89); an untitled design keeps the project.
    followFileProject(path);
  } else if (m_cloud != nullptr) {
    // A MitCad Cloud design left the window: its edit lock goes with it
    // (mitcad#6925).
    m_cloud->designClosed();
  }
  updateVersionStatus();
  m_profileFaces.clear();
  m_profileFacesAside.clear();
  m_viewer->forgetSketchesAside(); // mitcad#6402
  m_itemProfileFaces.clear();
  const QString openedState = isModified() ? QStringLiteral("modified") : QStringLiteral("unmodified");
  if (!activateError.isEmpty()) {
    qWarning().noquote() << QStringLiteral("The active component could not be set on opening: %1")
                                .arg(logname::text(activateError));
  } else if (!keptError.isEmpty()) {
    qWarning().noquote() << QStringLiteral("Opened with the root active; %1, active in the file, cannot be: %2 (%3)")
                                .arg(previousActive, logname::text(keptError), openedState);
  } else if (!keptActive.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Opened with %1 active, as saved (%2)").arg(keptActive, openedState);
  } else if (!previousActive.isEmpty() && previousActive != QStringLiteral("C0")) {
    qInfo().noquote()
        << QStringLiteral("Opened with the root active; %1 was active in the file (%2)").arg(previousActive, openedState);
  }
  reportRecompute(recomputed, milliseconds);
  if (!handOff.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Results handed over for %1: restored %2, evaluated %3")
                             .arg(label)
                             .arg(recomputed.value(QStringLiteral("restored")).toInt())
                             .arg(recomputed.value(QStringLiteral("recomputed")).toInt());
  }
  if (!store.isEmpty()) {
    reportStored(recomputed, persisted);
    // Display meshes stored count toward the store's size too (mitcad#858).
    if (meshing.stored > 0 && persisted.value(QStringLiteral("results")).toInt() == 0) {
      collectResultStoreGarbage();
    }
  }
  // Its browser rows as a design opens: folded when they would not fit
  // (mitcad#426).
  if (m_controller != nullptr) {
    // As this design was left on this computer (mitcad#6572).
    m_controller->designOpened(designFoldsRemembered() ? DesignFolds::load(QSettings(), path) : DesignFolds());
  }
  // Its first bodies are fitted into the view once (mitcad#467): a new
  // design's first body, not bodies shown again after all were hidden.
  m_viewer->expectFirstBodies();
  QElapsedTimer showing;
  showing.start();
  refreshScene();
  const qint64 viewMs = showing.elapsed();
  // The view's parts (mitcad#4561): a design of many bodies took most of
  // its open in them.
  // The bodies' with its listing and drawing (mitcad#4664).
  const QString viewParts = QStringLiteral("bodies %1 ms (listed %2 ms, drawn %3 ms), profiles %4 ms, "
                                           "sketches %5 ms, datums %6 ms, browser %7 ms")
                                .arg(m_refreshTimes.bodies)
                                .arg(m_refreshTimes.bodiesListed)
                                .arg(m_refreshTimes.bodiesDrawn)
                                .arg(m_refreshTimes.profiles)
                                .arg(m_refreshTimes.sketches)
                                .arg(m_refreshTimes.datums)
                                .arg(m_refreshTimes.browser);
  logOpenTimes(label, opening.elapsed(), readMs, milliseconds, recomputed, persisted, meshing, viewMs, viewParts);
  m_viewer->logFirstFrame(QStringLiteral("Open %1").arg(label), opening);
  // What the screen shows once the design's first frames are presented
  // (Windows, mitcad#2874: a window kept the Start page on the screen).
  mitcad::present::checkScreen(this, QStringLiteral("after a design opened"));
  if (newDesign) {
    logNewDesignActive();
  }
  if (!m_keepView) {
    // A new design is empty: its first view frames the origin the same way
    // whatever the window's size and the design before (mitcad#1000),
    // from the default view whatever the view looked at before, also Top
    // (mitcad#1809). A design read from a file opens at its home view, the
    // camera Home takes it to (refreshScene gave the viewer the design's
    // own, or none), instead of the first fit (mitcad#2671, GitHub
    // mitcad/Mitcad#763); one without a home view keeps the view's
    // direction, fitted.
    if (newDesign) {
      m_viewer->frameNewDesign(newDesignWithOrigin());
    } else if (!m_viewer->openAtHome()) {
      m_viewer->fitAll();
    }
    // The orbit's fixed center was a point of the design before
    // (mitcad#1791).
    if (m_viewer->orbitCenter()) {
      m_viewer->setOrbitCenter(std::nullopt);
    }
  }
  // The design is shown: the view's frames and what waited for the turns'
  // end follow (mitcad#5372); the edit lock below may ask in a dialog.
  turns.reset();
  // Its edit lock (mitcad#89): taken, or the same design's kept.
  m_locks->designOpened(path, readOnlyOpen);
  // A design opened, recovered or made new shows in the 3D view, not
  // under the Start page (mitcad#1258), unless only its units changed.
  if (!m_keepStartPage) {
    leaveStartPage();
  }
  // Its own panel arrangement, else the default panel layout, and its tab
  // color (mitcad#3634).
  designPanelLayoutOpened(previousPath);
  updateActions();
  // Its Parameters window, if it was open last (mitcad#6701); not for the
  // same design read again, nor for an untitled one only started again.
  if (!sameDesign && !m_keepStartPage) {
    m_parameterTableDue = true;
    queueParameterTableReopen();
  }
  return true;
}

void MainWindow::reportStored(const QJsonObject& recomputed, const QJsonObject& persisted) {
  const int results = persisted.value(QStringLiteral("results")).toInt();
  // Restored results whose bodies' shapes were never unpacked: states a
  // later result replaced (mitcad#858).
  const int restored = recomputed.value(QStringLiteral("restored")).toInt();
  const int packed = recomputed.value(QStringLiteral("restored_packed")).toInt();
  qInfo().noquote() << QStringLiteral("Result store: restored %1, evaluated %2; stored %3 (%4 bytes) in %5 ms; "
                                      "unpacked %6, skipped %7")
                           .arg(restored)
                           .arg(recomputed.value(QStringLiteral("recomputed")).toInt())
                           .arg(results)
                           .arg(persisted.value(QStringLiteral("bytes")).toInteger())
                           .arg(persisted.value(QStringLiteral("ms")).toDouble(), 0, 'f', 1)
                           .arg(restored - packed)
                           .arg(packed);
  for (const QJsonValue& failure : persisted.value(QStringLiteral("errors")).toArray()) {
    qWarning().noquote() << "Result store:" << logname::text(failure.toString());
  }
  if (results > 0) {
    collectResultStoreGarbage();
  }
}

void MainWindow::applyCacheSettings() {
  if (!documentFreeNow()) {
    return; // Preferences is not open during a job
  }
  m_document->set_result_store(rustStr(resultStoreDirectory().toUtf8()), rustStr(resultStoreBuildId().toUtf8()),
                               rustStr(documentName().toUtf8()));
  DocumentSession::refreshMemoryCacheBudgets();
  collectResultStoreGarbage();
}

void MainWindow::persistResults(const QString& label) {
  const QByteArray store = resultStoreDirectory().toUtf8();
  if (store.isEmpty()) {
    return;
  }
  const QByteArray buildId = resultStoreBuildId().toUtf8();
  const QByteArray storeLabel = label.toUtf8();
  const double minMs = resultStoreMinMs();
  Document& document = *m_document;
  QJsonObject persisted;
  try {
    runJob(
        QStringLiteral("results"), tr("Saving results of %1").arg(label),
        [&](ModelJob&) {
          // Saved under another name, the results are that file's now.
          document.set_result_store(rustStr(store), rustStr(buildId), rustStr(storeLabel));
          persisted = parseObject(document.persist_results(minMs));
        },
        JobLog::WhenSlow);
  } catch (const std::exception& e) {
    qWarning().noquote() << "Result store:" << logname::text(errorText(e));
    return;
  }
  reportStored({}, persisted);
}

bool MainWindow::installEmptyDocument(const QString& name, QString* error, const QString& preset) {
  QString reason;
  // A new, empty design (New, Close, an empty project, the open design
  // deleted) starts with its Component1 active, as the untitled design at
  // the start does (mitcad#898), not with the root as an import
  // (mitcad#426).
  const bool wasOpeningNewDesign = m_openingNewDesign;
  m_openingNewDesign = true;
  // In the default units for new designs (Preferences > General,
  // mitcad#1036), read now: a change of the preference changes no open
  // design, only the next new one.
  const QString units = GeneralSettings::load().newDesignUnits;
  // With the preferences' sketch display for new designs (mitcad#3618), read
  // now as the unit is: its initial state, no undo step.
  const QString display = newDesignSketchDisplayText();
  // Ground first component (mitcad#6033), read now as the unit is: its
  // Component1:1 grounded as its initial state, no undo step.
  const bool groundFirst = GeneralSettings::load().groundFirstComponent;
  // Its root's default material (mitcad#6570), read now too.
  const QString material = newDesignMaterialKey();
  const bool installed = installDocument(
      name.isEmpty() ? tr("Untitled") : name, QString(),
      [units, preset, display, groundFirst, material](ModelJob&) {
        return new_design_document_with(rustStr(units.toUtf8()), rustStr(preset.toUtf8()),
                                        rustStr(display.toUtf8()), groundFirst, rustStr(material.toUtf8()));
      }, reason);
  m_openingNewDesign = wasOpeningNewDesign;
  if (!installed) {
    if (error != nullptr) {
      *error = reason;
    } else if (!reason.isEmpty()) {
      sheetWarning(this, tr("MitCad"), tr("Could not create a new design:\n%1").arg(reason));
    }
    return false;
  }
  m_documentName = name;
  if (name.isEmpty()) {
    beginNewDesign();
  }
  updateWindowTitle();
  qInfo().noquote() << QStringLiteral("New design in %1").arg(units);
  qInfo().noquote() << QStringLiteral("New design sketch display: %1").arg(display);
  if (groundFirst) {
    qInfo().noquote() << QStringLiteral("New design with its first component grounded");
  }
  if (material != GeneralSettings::steelMaterial()) {
    qInfo().noquote() << QStringLiteral("New design with the default material %1").arg(material);
  }
  // A default material that was lost, after what New itself says.
  QTimer::singleShot(0, this, &MainWindow::showNewDesignMaterialNotice);
  return true;
}

void MainWindow::logNewDesignActive() {
  const DocumentSnapshot::Component* active = m_snapshot.component(m_snapshot.activeComponent);
  qInfo().noquote() << QStringLiteral("Opened the new design with %1 active")
                           .arg(active != nullptr ? active->name : m_snapshot.activeComponent);
}

// Leaves any command or sketch, so the next document starts idle.
void MainWindow::resetCommandState() {
  // Files that waited for the old document's command go with it, said
  // (mitcad#2281).
  dropArrivals(false);
  m_commandFinished = nullptr; // the document it would follow up on goes
  if (m_session) {
    m_session->discard(); // nothing to restore in a document that goes
  }
  m_commandSketches = CommandSketches(); // the old document's (mitcad#546)
  if (m_mode == Mode::Sketch) {
    leaveSketchMode();
  }
  if (m_mode == Mode::PickPlane) {
    m_mode = Mode::Idle;
    m_sketchCurve.clear(); // mitcad#7918
    updateModeBanner(); // the planes' pick order first (mitcad#844)
    inputActivated(SelectFilter());
  }
  // An annotation's pick and highlight are the old document's.
  endAnnotationPick();
  dropAnnotationHighlight();
  m_selection.clear();
  m_section = QJsonValue();
  // Show Surrounding Bodies' toggles are the old document's (mitcad#3114).
  m_surrounding.clear();
  // So are Set All to Transparent's groups (mitcad#3286).
  m_seeThrough.clear();
  // And its components' Individual Opacity (mitcad#8085).
  m_viewer->clearIndividualOpacities();
  // And a running Cycle Bodies (mitcad#3251).
  dropBodyCycle();
  // And CAM's Simulate: the player, a mill-turn setup's window, their
  // stock and tool (mitcad#4343, GitHub mitcad/Mitcad#1502).
  dropCamSimulation();
  // And the Folding panel's sheet (mitcad#6759).
  dropFolding();
  // And a test flight, whose aircraft is the old document's (mitcad#6077).
  endTestFlight(QStringLiteral("the design was replaced"));
}

void MainWindow::updateWindowTitle() {
  // The model's computed File name follows the name the title shows
  // (mitcad#6006); outside the title's timing, and only when it changed.
  tellModelFileName();
  ScopedTiming timing("title");
  // This runs at every refresh (each command, Undo, a selection change, each
  // step of a sketch drag), so nothing reaches the window system unless it
  // changed (mitcad#4322): Qt passes the title to the platform window again
  // at every setWindowModified() call, and on a native Wayland session with
  // client-side decorations each such call cost up to 50 ms (the decoration
  // painted and committed again), about 10 drag steps a second. The line
  // says what went to the window ("Timing title: ... ms, unchanged").
  QStringList changed;
  // The title text is set explicitly, so the file path below changes no
  // visible text ("[*]" is Qt's placeholder for the modified mark, shown
  // once, on every platform); on macOS it makes the proxy icon (Cmd-click
  // for the folders, drag the file from the title bar) and the dot in the
  // close button. An unsaved document has no path.
  const QString filePath = m_filePath.isEmpty() ? QString() : QFileInfo(m_filePath).absoluteFilePath();
  if (windowFilePath() != filePath) {
    setWindowFilePath(filePath);
    changed << QStringLiteral("file path");
  }
  // With the version (mitcad#1209), so the taskbar and the window switchers
  // show it.
  // When the Start page has no design open, use the page's name.
  // Edit in Place (mitcad#2321): the linked design in this design.
  // A Community publication opened read-only says so (mitcad#2978).
  const QString community = communityTabTitle();
  const QString titleName = m_noDesign            ? tr("Start")
                            : m_inPlaceHolder    ? tr("%1 in place in %2")
                                                       .arg(QFileInfo(m_inPlaceFile).fileName(), documentName())
                            : !community.isEmpty() ? community
                                                   : documentName();
  // A trial version says which trial it is (mitcad#5973).
  // And --experimental that it is on (mitcad#7998).
  const QString title =
      QStringLiteral("%1[*] - %2")
          .arg(titleName, windowProgramText(QApplication::applicationVersion(), unfinished::experimental()));
  if (windowTitle() != title) {
    setWindowTitle(title);
    changed << QStringLiteral("title");
  }
  const bool modified = isModified();
  // Not inside a held sketch drag's step (mitcad#4603): the mark passes the
  // title to the window system again (and to the frame's title, its tab
  // and the Window menu), which took 11 ms of the drag's first step on xcb.
  // It follows as the drag ends: the drop's refresh comes here again.
  const bool held = m_sketch != nullptr && m_sketch->draggingGeometry();
  if (isWindowModified() != modified && held) {
    changed << QStringLiteral("held drag: modified mark at the drop");
  } else if (isWindowModified() != modified) {
    // The mark's own time and where it went (mitcad#4899), to name the
    // cost xcb showed (11 ms, Wayland 0.29 ms): this window's title on the
    // window system when it is a window of its own; in a frame, the
    // frame's tab and its window's title log their own lines ("Timing
    // frame tab", "Timing frame title") inside this one.
    QElapsedTimer markClock;
    markClock.start();
    setWindowModified(modified);
    changed << QStringLiteral("modified mark (%1 ms, %2)")
                   .arg(static_cast<double>(markClock.nsecsElapsed()) / 1.0e6, 0, 'f', 2)
                   .arg(isWindow() ? QStringLiteral("this window's title") : QStringLiteral("in a frame"));
  }
  timing.setDetail(changed.isEmpty() ? QStringLiteral("unchanged") : changed.join(QStringLiteral(", ")));
  // Save follows the mark (its enabled() reads it), also after a save that
  // no other update of the actions follows (mitcad#1090).
  const QString sourceName =
      m_inPlaceHolder ? QFileInfo(m_inPlaceFile).fileName() : m_openedAsLinkedSource ? documentName() : QString();
  if (const CommandDef* saveDef = m_registry->find(QStringLiteral("file.save"))) {
    if (QAction* saveAction = m_registry->action(saveDef->id)) {
      saveAction->setEnabled(isAvailable(*saveDef));
      saveAction->setText(sourceName.isEmpty() ? tr("&Save") : tr("&Save Source %1").arg(sourceName));
    }
  }
  // So does Revert (mitcad#6256), with its reason while it is off.
  if (const CommandDef* revertDef = m_registry->find(QStringLiteral("file.revert"))) {
    m_registry->updateEnabled(*revertDef, isAvailable(*revertDef));
  }
  if (QAction* action = m_registry->action(QStringLiteral("file.save_version"))) {
    action->setText(sourceName.isEmpty() ? tr("Save &with Description…")
                                         : tr("Save Source %1 with &Description…").arg(sourceName));
  }
  // The first change since opening, not the opening's own (mitcad#7823): a
  // newer version on the remote is looked for (P12 remote).
  if (modified && !held && !m_changeNoted && !m_filePath.isEmpty() && m_remote != nullptr && hasOwnChanges()) {
    m_changeNoted = true;
    m_remote->firstChange();
  }
  // The chat's conversation follows the design (mitcad#947).
  noteChatDocument();
  // So do the design names in the floating panels' title rows and the tab:
  // every change of the design's name comes here (Save As, the first
  // save, the open design renamed or moved in the Projects panel, a
  // Community title, mitcad#4330). Only on a change: this runs with every
  // update of the actions.
  if (designCueName() != m_designCueShownName) {
    updateDesignCue();
  }
}

} // namespace mitcad
