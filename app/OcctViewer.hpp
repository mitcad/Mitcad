// SPDX-License-Identifier: MIT
#pragma once

#include <array>
#include <cstddef>
#include <cstdint>
#include <functional>
#include <map>
#include <memory>
#include <optional>
#include <set>
#include <string>
#include <tuple>
#include <unordered_map>
#include <unordered_set>
#include <utility>
#include <vector>

#include <QColor>
#include <QElapsedTimer>
#include <QHash>
#include <QImage>
#include <QJsonObject>
#include <QJsonValue>
#include <QMargins>
#include <QMetaObject>
#include <QOpenGLContext>
#include <QOpenGLWidget>
#include <QPoint>
#include <QPointF>
#include <QPointer>
#include <QPolygonF>
#include <QRect>
#include <QRectF>
#include <QRegularExpression>
#include <QSet>
#include <QSize>
#include <QSizeF>
#include <QString>
#include <QStringList>
#include <QSurfaceFormat>
#include <QtGlobal>

#include <AIS_InteractiveContext.hxx>
#include <AIS_Shape.hxx>
#include <AIS_ViewController.hxx>
#include <AIS_ViewCube.hxx>
#include <Aspect_TypeOfLine.hxx>
#include <Bnd_Box.hxx>
#include <Graphic3d_Camera.hxx>
#include <Graphic3d_ClipPlane.hxx>
#include <Graphic3d_LightSet.hxx>
#include <Graphic3d_MarkerImage.hxx>
#include <Graphic3d_PolygonOffset.hxx>
#include <Graphic3d_Structure.hxx>
#include <Graphic3d_Texture2D.hxx>
#include <Graphic3d_ZLayerId.hxx>
#include <SelectMgr_EntityOwner.hxx>
#include <SelectMgr_Filter.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <V3d_View.hxx>
#include <V3d_Viewer.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <gp_XYZ.hxx>

#include "LayoutGrid.hpp"
#include "cam/CamStock.hpp"
#include "framework/Appearances.hpp"
#include "framework/InactiveOpacity.hpp"
#include "framework/Selection.hpp"
#include "framework/SelectionScope.hpp"
#include "framework/SelectionStep.hpp"
#include "framework/Theme.hpp"
#include "library/PlacedLooks.hpp"
#include "mitcad/geometry/shape.hpp"
#ifdef Q_OS_MACOS
#include "platform/PrecisionTouchpadReports.hpp"
#endif
#include "view/Decals.hpp"
#include "view/ViewCubeLabel.hpp"
#include "view/ViewportSamples.hpp"
#include "view/FirstBodiesFit.hpp"
#include "view/ImageReferences.hpp"
#include "view/LatestPose.hpp"
#include "view/LiveResize.hpp"
#include "view/FrameGpuTimer.hpp"
#include "view/FrameQueue.hpp"
#include "view/MotionRelief.hpp"
#include "view/PaneCamera.hpp"
#include "view/NavigationTiming.hpp"
#include "view/PointClouds.hpp"
#include "view/PosedBodies.hpp"
#include "view/MeasurementDrawing.hpp"
#include "view/MeasureReadoutOverlay.hpp"
#include "view/SelectionLook.hpp"
#include "view/SketchEntityBatch.hpp"
#include "view/BodyEdgeLook.hpp"
#include "view/ViewLighting.hpp"
#include "view/ConstrainedCurveLook.hpp"
#include "view/ProfileFillLook.hpp"
#include "view/ProjectedCurveWidth.hpp"
#include "view/PlaneAndConstructionColors.hpp"
#include "view/LateRelease.hpp"
#include "view/RegionHighlights.hpp"
#include "view/SketchDashes.hpp"
#include "view/AnchoredDashes.hpp"
#include "view/ViewMatch.hpp"
#include "view/ViewNavigation.hpp"
#include "view/SpaceMouseOrbitCenter.hpp"
#include "view/SpaceMouseTiming.hpp"
#include "view/SpaceMouseWheelGuard.hpp"
#include "view/Navigation.hpp"
#include "view/OrbitWrap.hpp"
#include "view/WheelZoomGlide.hpp"
#include "view/MiddleHomeClick.hpp"
#include "view/MiddleRightChord.hpp"
#include "view/LeftRightChord.hpp"
#include "view/CubeBody.hpp"
#include "view/CubePlace.hpp"
#include "view/SharedByShape.hpp"
#include "view/HeldOwner.hpp"
#include "sketch/SketchView.hpp"
#include "simulate/FlightMath.hpp"
#include "simulate/SimulationGlyphs.hpp"

class OpenGl_Context;
class QNativeGestureEvent;
class QOpenGLContext;
class QPainter;
class QPointingDevice;
class QSurface;
class QScreen;
class QTimer;
class QToolButton;
class QTouchEvent;
class QWheelEvent;
class QWindow;

namespace mitcad {

#ifdef __APPLE__
namespace render {
class MacFrameLease;
class MacFrameDisplay;
struct FrameInfo;
struct Look;
}
#endif

struct SectionCaps; // framework/SectionPreview.hpp

class ViewCubeHomeButton;
class MouseGestureGuide; // view/MouseGestureGuide.hpp (mitcad#3225)
class ViewEdges;
struct ViewEdgePieces;
class MeshShading;
class BodyStencilFrame; // view/BodyStencil.hpp (mitcad#5232)
class PrintOverlayLabels;
class ViewLabels;
class FrameRateLine; // view/FrameRateLine.hpp (mitcad#7962)
class ViewPaintLayer;
class MeasurementOverlay;
class PickList;
class PickCloseUp; // view/PickCloseUp.hpp (mitcad#3544)
class UnmeshableBodies; // view/ViewTessellation.hpp (mitcad#4652)
struct PrintOverlay;
struct PlacedThreadRings; // view/ThreadRings.hpp (mitcad#6716)
struct ProxyMesh;
struct ViewGlState; // view/ViewGlState.hpp (mitcad#5171)
namespace cam {
struct ToolpathScene;
struct ToolSolid;
struct TableSolid;
struct StockMesh;
struct SectionMesh; // CamSection.hpp
struct UncutStock;
struct WorkZero;
}
namespace simulate {
struct ElementReading;
struct ReadingLine;
struct ReportInclude;
struct ReportPicture;
struct ResultsMesh;
}
namespace sheet {
struct StageMesh; // sheet/FoldingStage.hpp (mitcad#6759)
}

// The existing platform format for both viewport and global share context:
// macOS 4.1 core; Windows/Linux 4.5 compatibility. main() selects it before
// QApplication so document moves retain a compatible context and resources.
QSurfaceFormat viewportSurfaceFormat();
// Linux through EGL (mitcad#2292, framework/GraphicsStart.hpp): the format
// tried when a driver refuses the 4.5 compatibility one, its own highest
// compatibility version (as Qt's GLX integration fell back to a legacy
// context); and the format the start-up's check found working, which
// viewportSurfaceFormat() returns from then on.
QSurfaceFormat viewportFallbackSurfaceFormat();
void useViewportSurfaceFormat(const QSurfaceFormat& format);

// Identifies a sketch profile: (sketch feature uid, region key).
using ProfileKey = std::pair<std::string, std::string>;

// Whether two transformations are the same by value (TopLoc_Location's
// IsEqual compares its items, which differ for every new location).
bool sameTransformation(const gp_Trsf& a, const gp_Trsf& b);

// A body to show; its face names name what is picked on it.
struct BodyDisplay {
  enum class Style {
    Normal,
    New, // a body the previewed command makes: see-through blue, not pickable
    // A body a command picks through (mitcad#147): see-through in its own
    // colour, not pickable. setGhosts() draws whole occurrences so;
    // setActiveScope() draws inactive components with the same look, but
    // pickable (mitcad#420).
    Ghost,
    // A body the previewed command consumes as a tool, drawn where another
    // occurrence shows it (mitcad#561): see-through like the command's
    // tool preview (blue; neutral grey for a cut, CutTool, whose red marks
    // only what it removes, mitcad#6251), and pickable, so that the body
    // can be picked there too.
    Tool,
    CutTool,
  };
  std::string uid;
  std::shared_ptr<geometry::Shape> shape;
  Style style = Style::Normal;
  // Where an occurrence of a component puts the body (F6); identity in the
  // design's own coordinates. Picks on a placed body name the body's own
  // faces, edges and vertices, with the occurrence (U3).
  TopLoc_Location placement;
  // The occurrence that places the body (SelectionItem::occurrence): tells
  // repeated or placed bodies apart; empty in the root component.
  std::string occurrence;
  // Its appearance's colour (U4); the default grey when invalid.
  QColor color = QColor();
  // Its appearance's parameters for the rendered view (mitcad#46); an
  // empty id for the default look.
  Appearance appearance = Appearance();
  // Faces with appearances of their own (mitcad#53): their indices in the
  // shape (geometry::Shape's order), their colour and appearance.
  struct FaceLook {
    std::vector<int> faces;
    QColor color;
    Appearance appearance;
  };
  std::vector<FaceLook> faceLooks = {};
  // The way its own wood grain runs, in its coordinates (the `bodies`
  // query's `grain`: a Build panel whose Grain is set, mitcad#2604): its
  // textures laid along the grain follow it (render/GrainProjection.hpp,
  // rule 7.); none: each face's longest side.
  std::optional<std::array<double, 3>> grain = std::nullopt;
  // Owning component, shared by all its bodies and occurrences.
  std::string component;
  // Its index into the component palette (componentColorIndex): the colour
  // Component Colors gives it, as the timeline's band and the section caps
  // (mitcad#1041); -1 for the root, drawn in its section caps' colour.
  int componentColor = -1;
  // Transparent (mitcad#1093: the body's or an occurrence's display state):
  // a normal body in the shaded styles is drawn as a faint surface with
  // its edges in its own colour, hides nothing, and is picked only where
  // nothing else lies under the cursor (PickContext.hpp's setPickLast).
  bool transparent = false;
  // Cut by a section's plane (Section Analysis, Hide Above Sketch): its
  // faces are drawn behind the section caps on its cut faces (mitcad#784).
  bool sectioned = false;
  // The shape its clip cut, while `sectioned`: the caps are the clip's
  // faces in the plane that this shape has not there (a feature preview's
  // body, or the body at the marker; mitcad#943).
  std::shared_ptr<geometry::Shape> uncut = nullptr;
  // Its caps as the section worker worked them out with its clip
  // (mitcad#3086), while `sectioned` by a Section Analysis round; null when
  // the caps are worked out as the section is drawn (Hide Above Sketch, a
  // feature preview's clips).
  std::shared_ptr<const SectionCaps> caps = nullptr;
  // A made body's tone (Style::New, CommandDef::previewTone, mitcad#2691):
  // 0 the preview's blue (PreviewAdd), 1 its second tone for a piece beside
  // another (PreviewPiece), 2 a part that joins pieces (PreviewPart).
  int tone = 0;
  // Faded while a 2D sketch is edited (mitcad#3236: Fade Bodies): how
  // see-through a normal body in the shaded styles is drawn (0 not faded,
  // up to 1), with its edges faded as much towards the background. It is
  // picked as it would be otherwise, and hides nothing.
  double fade = 0.0;
  // A copy of the body nested on a stock sheet (mitcad#3698): the nest's
  // id and the copy's key there ("1/S01-3"), drawn where the nest places
  // it (`placement`) beside the body itself. Picks on it name the body's
  // own faces, edges and vertices with `occurrence`, as on the body: an
  // operation of the sheet's setup picked there machines every copy of
  // the body on the sheet. Empty for the body itself.
  std::string nestCopy = std::string();
  // Under a sketch being edited (mitcad#3839): its plain edges keep the
  // default look (the Edge role, one device pixel) whatever Preferences ›
  // Display › Body edge color and width say, so that the sketch's lines
  // stand apart from them (OcctViewer::setBodyEdgeLook).
  bool sketchBackdrop = false;
  // Shown flat (mitcad#210): `shape` is its valid Flat Pattern's developed
  // solid in the folded body's place, in the body's coordinates; what is
  // drawn on the body (its cosmetic threads, mitcad#5757) is drawn where
  // the Flat Pattern puts it.
  bool flat = false;
  // Moved by the shown explode view: a section cuts the body where it is in
  // the design, not where it is drawn (its thread rings, mitcad#8186).
  bool exploded = false;
};

// A body's face look as the view's and a preview's logs give it for UI
// tests (mitcad#5876): "<body> <appearance id> <number of faces>", with
// " textured" where the view draws the appearance's texture on them.
QString faceLookLog(const std::string& uid, const BodyDisplay::FaceLook& look);

// A sketch curve or point in model space.
struct SketchEntityDisplay {
  QString sketch;
  QString id;       // c3, p4
  QString geometry; // line, circle, arc, ellipse, point, ...
  TopoDS_Shape shape;
  bool construction = false;
  // How sketch mode draws it (U2): fully constrained geometry darker (light
  // on a dark background, mitcad#253), centre lines dash-dotted, projected
  // geometry purple.
  bool constrained = false;
  bool centerline = false;
  bool reference = false;
  // Shown only while a command uses its sketch (mitcad#546): drawn a little
  // lighter, as it hides again when the command ends.
  bool temporary = false;
  // The occurrence that places the sketch when it is a component's (the
  // shape is placed already); picks carry it.
  QString occurrence = QString();
  // A point that is a curve's centre (mitcad#3669): it keeps its marker with
  // Show points off, which hides only the points on curves.
  bool centre = false;
  // A point that no curve refers to (mitcad#3669): with Show points off it is
  // drawn as a small cross, so that it can still be found.
  bool lone = false;
  // The shaded colour (sRGB) of the face the sketch lies on, when its plane
  // is a face of a body: the face's own appearance, else its body's, else
  // the default look (mitcad#2034). Invalid on a construction or an origin
  // plane. On a light background only a dark one gets the curves' halos.
  QColor faceColor = QColor();
  // What the shape is made from (the entity's solved geometry, the sketch
  // frame, the style and the placement): an entity shown with the same
  // signature keeps its display (setSketchEntities). Empty: always new.
  QString signature = QString();
  // Made by the applied preview of a sketch command (mitcad#6690): drawn as
  // the drawing tools draw what the next click makes, not in the colours of
  // the sketch's own geometry, until OK keeps it.
  bool previewed = false;
};

// The shapes of a sketch's entities as their last build made them
// (mitcad#4813; sketchEntities in framework/ModelShapes): by entity id, the
// signature each was built from and its shape, in the sketch's own place
// (before an occurrence moves it). An entity whose signature is the same
// takes its shape from here instead of being built again; each build
// leaves its own here for the next. `built` and `kept` count the last
// build's entities made anew and taken from here.
struct SketchShapeCache {
  QHash<QString, std::pair<QString, TopoDS_Shape>> shapes;
  int built = 0;
  int kept = 0;
  // The last build's inputs and its entities (mitcad#5335): the same
  // inputs (the sketch's uid, frame, face, entities and texts, and the
  // curves on its face) make the same entities, taken whole instead of
  // each entity read and signed again (half a second for a dense drawing
  // at each refresh). Shared, so that a copy of the cache (itemShape's)
  // copies none of them. Null: none kept.
  QString uid;
  QJsonValue frame;
  QJsonValue surface;
  QJsonValue entities;
  QJsonValue texts;
  QJsonObject onFace;
  std::shared_ptr<const std::vector<SketchEntityDisplay>> last;
};

// An origin or construction plane, axis or point.
struct DatumDisplay {
  QString uid;
  SelectKind kind = SelectKind::Plane;
  TopoDS_Shape shape;            // placed already
  QString occurrence = QString(); // as for sketch entities
  // The picked item's geometry; empty: the kind's name. An Intersection
  // Curve's is featureCurveGeometry() (mitcad#1417).
  QString geometry = QString();
  // A coordinate system's triad (mitcad#1775): 0, 1 or 2 for the line of
  // its X, Y or Z, drawn solid in that axis's colour; -1 for any other.
  int axis = -1;
  // A triad's line in another color than its axis's: a drawn joint's Z in
  // its side's color (mitcad#4351); none for the axis's own.
  std::optional<ColorRole> axisRole = std::nullopt;
  // Drawn over the bodies, without depth, and picked before them: a drawn
  // joint's frame (mitcad#4351), which lies where the parts meet, as the
  // joint highlight's triads show through them.
  bool overBodies = false;
  // The root's origin while another component is active (mitcad#3322):
  // drawn pale whatever Ghost inactive components says, and not pickable,
  // so that a click takes the active component's own origin.
  bool dimmed = false;
  // An origin datum of the active component drawn at a size on the screen
  // (Size Screen, mitcad#1748, #3322): its shape is in device pixels, turned
  // as the occurrence turns the component, and scaled about this point,
  // where the occurrence places the component's origin.
  std::optional<gp_Pnt> screenAnchor = std::nullopt;
  // A construction plane or axis drawn at a size on the screen (Keep Screen
  // Size, mitcad#4634): with `screenAnchor` (where it is drawn, about the
  // middle of its extent) whatever the origin's preference; its shape is
  // in device pixels, turned as it lies in the design. Its highlights and
  // picks follow the same scale.
  bool keepScreenSize = false;
  // A construction curve, drawn behind faces too in the hidden-edge styles
  // (mitcad#8053, OcctViewer::updateCurvesBehindFaces).
  bool behindFaces = false;
};

// A selected item drawn in its input's colour.
struct HighlightDisplay {
  SelectionItem item;
  TopoDS_Shape shape;
  QColor color;
  // The joint highlight's (mitcad#523): a highlight that takes no clicks
  // (a click goes to what lies under it), and a light one, a faint tint
  // of a whole occurrence drawn under the others.
  bool pickable = true;
  bool light = false;
  // A whole body or component held by a command's selection input
  // (mitcad#2069): a fill as faint as the light tint's, its face
  // boundaries kept in the colour at the highlight width, and no copy
  // through the bodies, so that it neither reads as an error nor lies over
  // the command's preview. The idle selection keeps the plain look.
  bool faintWhole = false;
  // No copy through the bodies (InputDef::withoutThroughCopy, mitcad#4533:
  // Mount Component's Place On, whose copy lay over the component on
  // it): the highlight shows only where nothing is in front of it.
  bool noThroughCopy = false;
  // A pick of a milling outline input (InputDef::edgesFirst, AF3b P4:
  // Contour's Outlines, 2D Chamfer's Edges, Pocket's and Adaptive
  // Clearing's Areas): an edge or curve drawn bolder than other picks, as
  // asked for by a machinist: kOutlinePickExtraWidth wider than
  // the Selected line width, in the colour at full saturation and
  // brightness (outlinePickColor), over a darker rim, and its copy through
  // the bodies stronger. Faces, and every other command's picks, keep the
  // plain look; Preferences › Display is unchanged.
  bool outline = false;
  // Original topology for a face/edge overlay's boundary picks, including
  // while a command preview replaces the displayed body.
  std::shared_ptr<geometry::Shape> body = nullptr;
  bool throughSolid = false; // feature inspection: boundaries remain visible behind solids
  // The hover's look (mitcad#1041: the timeline's hover as the Browser's,
  // setBrowserHover): faces as the view's hover draws them in sight, and
  // fainter through what hides them, their boundaries opaque; not pickable.
  bool hoverLook = false;
  // A feature's inputs where they were (mitcad#957): the shape is lines (a
  // Fillet's picked edges), drawn as edges in the colour whatever the
  // item's kind. With throughSolid, dashed where a solid hides them.
  bool inputLines = false;
  // Diagnostic alternatives for whole-body overlay cost (mitcad#770).
  // Production callers keep the normal transparent, bounded presentation.
  bool opaqueWholeBody = false;
  bool wholeBodyBoundaries = true;
  // The fill of a face's, feature's, profile's, plane's, body's or
  // component's highlight (mitcad#4295, Preferences › Display › Selected
  // face color); its boundary lines, an edge's, a curve's and a point's
  // highlight stay in `color`. Invalid (the default) fills in `color`. Set
  // by the idle selection's callers only (MainWindow::updateIdleHighlights).
  QColor fillColor = QColor();

  // The colour the faces are filled with: fillColor, or color.
  QColor fill() const { return fillColor.isValid() ? fillColor : color; }
};

// How bodies are drawn (U5).
enum class VisualStyle {
  Shaded,               // faces only
  ShadedVisibleEdges,   // faces and the edges in sight (the default)
  ShadedHiddenEdges,    // also the edges behind faces, dashed
  Wireframe,            // edges only
  WireframeHiddenEdges, // edges in sight, those behind faces dashed
  // Appended last, so that a stored style keeps its meaning (mitcad#2155).
  WireframeVisibleEdges, // edges in sight only, none behind faces
  // Every shown body faint in its own colour, as the bodies outside the
  // active component are drawn (mitcad#3256); appended last as above.
  Translucent,
  // Drawn as Shaded; the body under the pointer drawn see-through in the
  // hover colour with its edges, those behind its faces too (mitcad#5160,
  // OcctViewer::updateHoverReveal); appended last as above.
  ShadedHiddenEdgesOnHover,
};

// How the orientation cube is projected (mitcad#774): as the view is
// (the default), always orthographic, or always in a perspective of its own.
enum class CubeProjection { FollowView, Orthographic, Perspective };
// Its id in the settings and the logs: "follow-view", "orthographic" or
// "perspective".
QString cubeProjectionId(CubeProjection projection);

// The view camera's projection as View › Camera chooses it: orthographic,
// perspective, or Perspective with Orthographic Faces (mitcad#2473),
// perspective except while the camera looks exactly along one of the six
// face directions or in a 2D sketch edit (view/FaceProjection.hpp).
enum class CameraProjection { Orthographic, Perspective, PerspectiveOrthographicFaces };
// Its id in the logs and the MCP: "orthographic", "perspective" or
// "perspective with orthographic faces".
QString cameraProjectionText(CameraProjection projection);

// What a left drag without keys that starts on a body does (mitcad#150):
// the view's window selection, the owner's drag, or neither (refused: the
// owner says why).
enum class OccurrenceDragStart { Select, Drag, Refuse };

// Dragging components in the view (mitcad#55): a left drag without keys
// that starts on a body `accepts` takes is the owner's instead of a window
// selection (a click there still picks); one it refuses is neither, and
// `refused` is called once the pointer has moved. Points are in the
// design's coordinates: where the press hit the body, and where the
// pointer is (OccurrencePointer).
//
// Where the pointer is during such a drag: the point on the plane through
// the grabbed point that faces the viewer; the pointer's ray (mitcad#4053:
// a point of it and its direction into the view; none where the view has
// none), along which a joint drag keeps the grabbed point under the
// pointer; and the pointer in the widget (logical pixels).
struct OccurrencePointer {
  gp_Pnt target;
  std::optional<std::pair<gp_Pnt, gp_Dir>> ray;
  QPointF position;
};
struct OccurrenceDrag {
  std::function<OccurrenceDragStart(const SelectionItem&)> accepts;
  std::function<void(const SelectionItem&)> refused;
  std::function<void(const SelectionItem&, const gp_Pnt&)> started;
  std::function<void(const OccurrencePointer&)> moved;
  // `cancelled`: a dialog took the mouse (P7), or the pointer left the plane.
  std::function<void(const OccurrencePointer&, bool cancelled)> finished;
};

// A left drag a command takes on a plane of its own (mitcad#3997: Place
// Component's block of grid cells; CommandDef::dragPlane, the owner a
// CommandSession). A left press without keys (but see selectionKeys) that
// is not the navigation's, not on the orientation cube, a handle or a panel
// over the view, asks `pressed` with the press's place (widget pixels): true
// holds the press, and the view starts no window selection and gives OCCT
// nothing. Each move
// past the click distance and on gives `moved` the pointer's place, the
// release `finished`; Escape, the pointer cut off (cancelPointerInteraction)
// or a release without a drag gives `cancelled`, and such a release then
// reaches the view as the click it was.
struct PlaneDrag {
  // Presses with Shift or Ctrl held are asked too, where the navigation
  // does not take them (mitcad#7440: Edit Form's box over the cage;
  // OcctViewer::pointerModifiers tells which).
  bool selectionKeys = false;
  std::function<bool(const QPointF&)> pressed;
  std::function<void(const QPointF&)> moved;
  std::function<void(const QPointF&)> finished;
  std::function<void()> cancelled;
};

// A camera that can be saved (named views): in design coordinates, mm.
struct CameraState {
  gp_Pnt eye;
  gp_Pnt target;
  gp_Dir up = gp_Dir(0, 0, 1);
  // The projection in use (a stereo camera's is a perspective one).
  bool perspective = false;
  double height = 250.0; // of the view at the target
  // Perspective with Orthographic Faces (mitcad#2473): the camera follows
  // it, `perspective` then says what it gives along this direction.
  bool orthographicFaces = false;
};

// Where a folding sheet is drawn (setSheetStage): an occurrence's placement
// and the body's color there.
struct SheetStagePlace {
  TopLoc_Location placement;
  QColor color;
  bool operator==(const SheetStagePlace& other) const {
    return placement == other.placement && color == other.color;
  }
};

// 3D view: Qt owns the OpenGL context and the widget's framebuffer object,
// OCCT renders the scene into it.
//
// Navigation by default: middle drag pans, Shift + middle drag orbits and
// the wheel zooms about the cursor (setNavigation offers the other
// schemes). Left click picks, left drag picks with a window (left to right:
// what lies inside; right to left: what it touches too). Picks are reported
// as model names (SelectionItem); the view itself keeps no selection, the
// owner draws it with setHighlights().
//
// The orientation cube (upper right) turns the view when its faces, edges
// and corners are clicked and orbits when it is dragged; the house above
// it goes home, a right click on it opens the owner's cube menu.
// It is the view a 2D sketch is edited in (SketchView, mitcad#5845), as a
// drawing sheet is for a drawing sketch.
class OcctViewer : public QOpenGLWidget, public AIS_ViewController, public SketchView {
  Q_OBJECT

public:
  // How a command preview's tool body is drawn.
  enum class PreviewStyle {
    Add,    // blue: a new body or material a Join adds
    Remove, // red: material a Cut removes
    Failed, // red outline: the feature fails
    Datum,  // blue, nearly opaque, over picked references: a construction
            // feature's plane, axis or point (mitcad#446)
    Interference, // overlapping volume an inspection found: a problem, in the
                  // error's colour, apart from the cut's red (mitcad#1041);
                  // in the topmost layer, seen through the bodies that
                  // contain it, a fifth see-through, its boundary in the
                  // same role (mitcad#5423)
    ExtendedTool, // orange, see-through: a split's or trim's tool as the
                  // feature extends it (mitcad#712)
    MeasurementWire, // opaque dimension lines through the measured bodies
    Curve, // an Intersection Curve's curve, as the finished one is drawn: a
           // solid line in the axes' colour (mitcad#1496)
  };

  explicit OcctViewer(QWidget* parent = nullptr);
  ~OcctViewer() override;
  void setVisible(bool visible) override;

  // Display settings (U5).
  void setVisualStyle(VisualStyle style);
  void setComponentColors(bool on);
  bool componentColors() const { return m_componentColors; }
  // While Component Colors is on, the bodies drawn anew in the component
  // palette in effect (mitcad#3134: Preferences › Display › Component colors
  // changed); nothing while it is off.
  void recolorComponentBodies();
  // Every body drawn anew from its faces' triangulations, which changed
  // (the small circles' choice, mitcad#879: their display meshes made
  // again): the objects drawn keep the meshes they were made from.
  void redrawBodies();
  VisualStyle visualStyle() const { return m_visualStyle; }
  void setNavigation(const NavigationSettings& settings);
  bool UpdateZoom(const Aspect_ScrollDelta& delta) override;
  // A drag bound to Zoom follows the pointer's vertical motion: up zooms
  // in, down out, sideways not at all (mitcad#1867).
  bool UpdateMousePosition(const NCollection_Vec2<int>& point, Aspect_VKeyMouse buttons,
                           Aspect_VKeyFlags modifiers, bool emulated) override;
  const NavigationSettings& navigation() const { return m_navigation; }
  // Mouse gestures (mitcad#3225, view/MouseGestures.hpp): the right drag
  // of mouseGestureKeys, released in a direction the navigation's gestures
  // give a command, emits mouseGestureCommand with that command, while the
  // guide shows during the drag. `idle`: whether the view takes a gesture
  // now (no command or sketch tool running); `name`: a command's name for
  // the guide (empty: no such command); `available`: whether it runs now.
  // Without hooks no gesture starts.
  struct MouseGestureHooks {
    std::function<bool()> idle;
    std::function<QString(const QString&)> name;
    std::function<bool(const QString&)> available;
  };
  void setMouseGestureHooks(MouseGestureHooks hooks) { m_gestureHooks = std::move(hooks); }
  // Middle click accepts (mitcad#4136, NavigationSettings::middleClickAccepts):
  // `accepts` tells whether the window takes a still middle click as its
  // OK now (a command panel open, a sketch tool drawing). While the
  // preference is on and it does, such a click emits middleClickAccepted
  // instead of the mapping's own middle click (middleClicked), and a
  // middle double-click it begins does nothing more (no home view, no
  // fit). Without the hook, or with the preference off, as before.
  void setMiddleClickAccepts(std::function<bool()> accepts) { m_middleClickAccepts = std::move(accepts); }
  // Select Parent and Select Child by the wheel (mitcad#5212,
  // framework/SelectionStep.hpp): a mouse wheel turned with Ctrl and Shift
  // alone (Command and Shift on macOS) while `available` says the window
  // steps its selection (no command, no sketch) calls `step` once per whole
  // notch, positive up, instead of zooming; logged "View wheel steps the
  // selection up" / "down". A scroll that follows the bindings table or the
  // default mapping's pan (navigationScrollRoute), a trackpad's scroll, and
  // the wheel with other keys or none are as before.
  void setSelectionStepWheel(std::function<bool()> available, std::function<void(int)> step) {
    m_selectionStepAvailable = std::move(available);
    m_selectionStep = std::move(step);
  }

  // Alt held picks the whole body under the pointer, Alt+Shift the component
  // that holds it (mitcad#8142, framework/SelectionStep.hpp: WholePick;
  // app/command-notes/whole-picks.md). While the window offers it, the hover
  // and a click look for bodies only, whatever the pick filter; hidden bodies
  // and those set not selectable stay out of reach. The keys held as a button
  // goes down decide its click; a key pressed or released with the buttons up
  // picks again under the resting pointer. Logged "View picks whole: body" /
  // "component" / "off".
  struct WholePickHooks {
    // What the window takes now for what the keys ask: the same, or None (a
    // sketch, an input that takes no such item). Asked also while a job runs.
    std::function<WholePick(WholePick)> offered;
    // Whether that item (a body or a component) can be taken.
    std::function<bool(const SelectionItem&)> takes;
    SelectionStepLookup lookup;
  };
  void setWholePick(WholePickHooks hooks) { m_wholePickHooks = std::move(hooks); }
  // The guide while a gesture is dragged (hidden otherwise), for UI tests.
  const MouseGestureGuide* mouseGestureGuide() const { return m_gestureGuide; }
  // The action of the pointer move gesture under way (mitcad#2784), None
  // without one.
  NavigationAction pointerMoveAction() const override {
    return m_pointerMove ? m_pointerMove->action : NavigationAction::None;
  }
  // Whether a press of `button` with `keys` at `position` (widget pixels)
  // navigates the view by the active scheme: a binding of the button and
  // keys (the left one with F4 held in MiddlePanF4), or the orientation
  // cube's drag (mitcad#2369: a tutorial step leaves such a left press to
  // the view).
  bool navigationPress(const QPoint& position, Qt::MouseButton button, Qt::KeyboardModifiers keys);
  // A 3D mouse's motion (mitcad#951, view/SpaceMouseView.cpp): the camera
  // moves by these rates at each frame (the time between the frames)
  // until they are zero, in the 3D mouse's Navigation mode (turning about
  // the mouse orbit's centre, or about the eye in Fly) and with its Lock
  // horizon (mitcad#978). Zero rates end the motion and log "3D mouse
  // motion: …".
  void setSpaceMouseRates(const SpaceMouseRates& rates);
  // The 3D mouse's cap deflected past its dead zone or back at rest, at
  // every report, whatever moves the view (mitcad#1981): the wheel is
  // ignored while it is deflected and for a short time after
  // (SpaceMouseWheelGuard.hpp), as the driver's emulated wheel steps come
  // then, even for an axis that is switched off or locked here.
  void spaceMouseInput(bool deflected);
  // Who gives the 3D mouse's rates (mitcad#3226): an MCP connection's
  // ui_navigate (its id), or the device (nullopt, the default). The camera
  // resource names the motion's frames, and the projection it takes again
  // as it ends, as that connection's (CameraCause::Mcp) instead of the
  // user's navigation.
  void setSpaceMouseConnection(const std::optional<QString>& connection) { m_spaceMouseConnection = connection; }
  // The selection's centre for the 3D mouse's Orbit center Selection in
  // Object mode (mitcad#4007, view/SpaceMouseOrbitCenter.hpp): asked once
  // as a turn begins, outside the frame's paint; none when nothing
  // selected has a place, and the turn then goes about the middle of what
  // is shown. MainWindow gives it.
  void setSpaceMouseSelectionCenter(std::function<std::optional<SpaceMouseSelectionCenter>()> center) {
    m_spaceMouseSelectionCenter = std::move(center);
  }
  // The point the last 3D mouse turn turned about (UI tests).
  const std::optional<gp_Pnt>& lastSpaceMousePivot() const { return m_lastSpaceMousePivot; }
  // View › Turntable (mitcad#3249, view/LiveTurntableView.cpp): the view
  // turned on and on from where it is, about the design's Z axis through
  // the middle of the shown bodies' box (framedBodiesBox; the view's target
  // without bodies), by Export Turntable's camera (turntableCamera, eye, target and
  // up turned together), at the navigation settings' turntableSpeed read
  // at each frame; the zoom and the projection are kept (Perspective with
  // Orthographic Faces is in perspective while it turns, as during a 3D
  // mouse's motion). It is a navigation while it turns (isNavigating: the
  // rendered view waits for its end). stopTurntable stops it, and so do
  // the user's navigation (a press that navigates, the wheel, a gesture,
  // the arrow keys, the 3D mouse), a camera command (Look At, Fit, a
  // standard or named view, Home, the cube, a sketch's view), the camera
  // moved by anything else, other bodies shown (not a playback's poses,
  // setBodies' PlaybackPose, mitcad#3568) and the view hidden. Logs
  // "View turntable on: …", "View turntable: <n> full turn(s) at <s>
  // deg/s" and "View turntable off (<why>): …" with what the camera did
  // (view/LiveTurntable.hpp); turntableChanged follows each change. False
  // (and a log line) when the view cannot turn yet (no window).
  bool startTurntable();
  void stopTurntable(const QString& why);
  bool turntableOn() const { return m_turntable.has_value(); }
  // Export Turntable's Preview (mitcad#5433, view/TurntablePreviewView.cpp):
  // beginTurntablePreview stops View › Turntable and makes the view a
  // navigation while the preview plays (the rendered view waits, as for
  // View › Turntable); showTurntablePreviewCamera puts a frame's camera on
  // the view at once, without a glide (its eye, target, up and projection,
  // and the height it shows in the view's own aspect) and gives the
  // direction drawn with; turntablePreviewMoved says whether anything else
  // moved the camera since the preview last set it; endTurntablePreview
  // puts `start` back (a null one leaves the camera where another move
  // took it) and lets the camera rest.
  void beginTurntablePreview();
  gp_Dir showTurntablePreviewCamera(const occ::handle<Graphic3d_Camera>& camera);
  bool turntablePreviewMoved() const;
  void endTurntablePreview(const occ::handle<Graphic3d_Camera>& start);
  // A test flight and a flight mode (mitcad#6077, view/FlightView.cpp): the
  // design stays where it is; the ground's grid, the aircraft's shadow on it
  // and, when `flown`, the horizon move behind the bodies, and the camera
  // with them. `span`: the wing's (mm), for the grid's cells. Flown, the
  // view is a perspective one without its cube, and the arrows, A, D, W, S,
  // Space and Escape are the flight's while the view has the keyboard
  // (flightKey, flightKeysLost). showFlight draws one picture: `camera` in
  // the ground's axes, or null for the user's own, which stands still over
  // the ground; the first picture is the steady flight. endFlightView puts
  // the camera (a flown one's), the projection, the cube and the layout
  // grid back. `images`: the half that is not modeled, its bodies drawn a
  // second time as they look now, mirrored, never picked. Logs "Flight view
  // on: …", "Flight view mirror images: 1" and "Flight view off".
  void beginFlightView(double span, bool flown, const simulate::MirrorImages& images);
  void showFlight(const simulate::GroundPlace& ground, const simulate::FlightPose& pose,
                  const simulate::FlightCamera* camera);
  void endFlightView();
  bool flightView() const { return m_flight.on; }
  // The background: a vertical gradient from top to bottom, or one colour.
  void setBackground(const QColor& top, const QColor& bottom, bool gradient);
  // The layout grid on the grid plane (XY, or the sketch plane): `step`
  // mm between lines, or a step that follows the zoom when 0.
  void setGrid(bool shown, double step);
  // The design's length unit (mitcad#1210): the automatic step's series
  // (an inch series in a design in in or ft, GridSpacing.hpp) and the
  // unit the grid's spacing is logged in.
  void setGridUnit(const QString& unit);
  void setGridPlane(const gp_Ax3& plane);
  // The sketch being edited lies on a cylindrical or conical face
  // (mitcad#1853): the grid is not drawn then. Its layer lies under the
  // bodies, so lines on the face would be covered by the face itself and
  // show only where they leave it, round the surface through the body.
  // The grid's setting and its spacing (what sketch points snap to) stay.
  void setGridOnCurvedFace(bool curved) override;
  // The grid's minor step now (mm), shown or not: what sketch points snap to.
  double gridStep() const override;
  // The faces where Section Analysis or Hide Above Sketch cuts the bodies
  // (caps), drawn over the cut and hatched along `plane`'s axes. One group
  // per colour (mitcad#382: the timeline colour of the bodies' component; an
  // invalid colour is the default one), each hatched in a darker shade of
  // its own; none clears them.
  struct SectionCap {
    TopoDS_Shape faces;
    QColor color = QColor();
    // The group's hatch when it was worked out with the clips (mitcad#3086:
    // on the section worker, in the direction the group's place gives it,
    // a null shape for no lines); worked out here from `faces` otherwise.
    std::optional<TopoDS_Shape> hatch = std::nullopt;
    // The spacing (mm) of a hatch worked out here (mitcad#5023): the
    // section's one spacing (sectionHatchSpacing of the bodies shown); 0
    // takes the group's own caps' size.
    double hatchSpacing = 0.0;
  };
  // `cuts`: some body shown is cut or taken away at the plane, also one
  // without a cap there (a surface; mitcad#6956).
  void setSectionCaps(const std::vector<SectionCap>& caps, const gp_Ax3& plane, bool cuts = false);
  // While Section Analysis' cut at a new plane is still worked out
  // (mitcad#8164): the design's bodies, as they are drawn, and the caps of an
  // older cut are shown only on the side of `kept` that its normal points
  // to. A plane set again only moves: nothing is drawn anew. The next
  // setBodies() ends it, as none does.
  void setSectionStandIn(const std::optional<gp_Pln>& kept);
  // Cosmetic threads: rings on the threaded faces, drawn over the bodies
  // and not pickable, a part's placed for each of its occurrences
  // (view/ThreadRingsOverlay.cpp, mitcad#6716); none clears them. The plane
  // of a section shown clips them, but not PlacedThreadRings::whole
  // (mitcad#8186).
  void setThreads(const std::vector<PlacedThreadRings>& threads);
  // The punched forms drawn on sheets shown flat (mitcad#3265): lines on
  // the Flat Pattern's viewed surface in the threads' color, not pickable;
  // null clears them.
  void setFlatForms(const TopoDS_Shape& lines);
  // Print Analysis (mitcad#620, view/PrintOverlay.cpp): the overhang and
  // thin-wall triangles drawn over the bodies in their colours, not
  // pickable, a marker and a label at the thinnest point, the narrow gaps'
  // closest points over everything with a marker at the smallest
  // (mitcad#1519) and the legend in the lower left corner; an empty overlay clears them. Logs "Print
  // overlay: …" when it changes. The overlay's colours are its categories'
  // roles for the view's background (mitcad#1041), drawn again when the
  // background turns from light to dark or back.
  void setPrintOverlay(const PrintOverlay& overlay);
  // The colors of PrintOverlay::draft's three classes on a background: a
  // Draft Analysis' (towards the pull, needs more draft, against the pull)
  // or an Accessibility Analysis' (reached, not reached, in part).
  static std::array<QColor, 3> classColors(bool accessibility, bool dark);
  // A drawing over the whole view painted with QPainter (in view pixels)
  // that the view draws itself, in its overlay layer, instead of a widget
  // over the view (mitcad#2296, view/ViewPaintLayer.hpp): `paint` is called
  // while the view draws a frame, when the layer asked for it or the camera
  // moved. Owned by `owner` (the view when null; one that ends with the
  // view or before it), hidden until shown; `name` names it in the "View
  // navigation" line.
  ViewPaintLayer* addPaintLayer(const QString& name, std::function<void(QPainter&)> paint, QObject* owner);
  // Filament changes (mitcad#1643, view/FilamentChangeOverlay.cpp): while
  // Send to Slicer's Filament changes section is open, the bodies in their
  // print colours by height (triangles of one colour each, nine numbers per
  // triangle, design mm, drawn over the bodies) and each change's ring at
  // its height (six numbers per segment, over the bodies); empty clears
  // them. Logs "Filament change overlay: …" when it changes.
  void setFilamentChangeOverlay(const std::vector<std::pair<QColor, std::vector<float>>>& bands,
                                const std::vector<float>& rings);
  // An explode view's trail lines (mitcad#2113, view/ExplodeTrailOverlay.cpp):
  // thin dashed lines over the bodies, in the edges' color, six numbers
  // (design mm) per line; never picked. Empty clears them. Logs "Explode
  // trails: n line(s)" when it changes.
  void setExplodeTrails(const std::vector<float>& lines);
  // CAM toolpaths (mitcad#1013, view/CamToolpathOverlay.cpp): the shown
  // setups' toolpaths as lines over the bodies (rapids dashed, cuts solid,
  // entries in their own colour, the current operation's thicker in the
  // selection's colour, an operation out of date dotted and muted) and
  // Simulate's tool as a cylinder; never picked. An empty scene clears
  // them. Logs "CAM toolpath overlay: …" when it changes.
  void setCamToolpaths(const cam::ToolpathScene& scene);
  // Only what moves with Simulate's tool (its lines, its point, a lathe's
  // parts): `scene.groups` is not looked at, the lines stay as they are.
  void moveCamToolpathTool(const cam::ToolpathScene& scene);
  // Simulate's stock (mitcad#1013, view/CamStockOverlay.cpp): the stock as
  // cut so far as a surface, lit and a little see-through, grey, or shaded
  // by the material it leaves over the part (CamLeftThin to CamLeftThick,
  // a cut into the part CamGouge); never picked. An empty mesh clears it.
  // Logs "CAM stock overlay: …" when it changes.
  void setCamStock(const cam::StockMesh& mesh);
  // The same in tiles (simulation S4c, cam::StockTiling): `setCamStockTiles`
  // replaces them all (one mesh per tile, empty ones drawn as nothing),
  // `updateCamStockTiles` only the tiles given (by number), so that a frame
  // of the player draws again only what its cut touched. Logged as one
  // stock ("CAM stock overlay: …", the tiles' sums).
  void setCamStockTiles(const std::vector<cam::StockMesh>& tiles);
  // How Simulate's stock looks (S6-4): its material's colour and finish,
  // for the tiles shown after it.
  void setCamStockLook(const cam::StockLook& look);
  const cam::StockLook& camStockLook() const { return m_camStockLook; }
  void updateCamStockTiles(const std::vector<std::pair<int, cam::StockMesh>>& changed);
  // Simulate's tool as solids (simulation S4a, view/CamToolSolidOverlay.cpp,
  // cam::toolSolid): its parts lit in their colours (the flutes in the
  // handles' colour, the shank, holder and spindle nose in steel greys, a
  // lathe insert gold), see-through when asked, in the stock's layer so
  // the stock hides what is inside it; never picked. Built in the tool's
  // frame once per tool, then moved by setCamToolPlace. An empty solid
  // clears it. Logs "CAM tool solid overlay: …" when it changes.
  void setCamToolSolid(const cam::ToolSolid& solid, bool seeThrough);
  // The machine's table in Simulate (FX1, view/CamTableOverlay.cpp,
  // cam::tableSolid): in the design's layer, under the stock's; never
  // picked and left out of Fit. An empty one clears it.
  void setCamTable(const cam::TableSolid& table);
  // The setup's fixtures in Simulate (FX2, cam::fixturesSolid): as the
  // table, but in the stock's layer, see-through when asked.
  void setCamFixtures(const cam::TableSolid& fixtures, bool seeThrough);
  // Where the tool solid's frame is: its origin (the tip) and its X, Y and
  // Z axes in the design.
  void setCamToolPlace(const std::array<double, 3>& origin, const std::array<double, 3>& x,
                       const std::array<double, 3>& y, const std::array<double, 3>& z);
  // The uncut stock (mitcad#2552, view/CamStockOverlay.cpp,
  // cam::uncutStockOfSetups): the shown setups' stock before any cut,
  // see-through in CamStock's colour with its edges thin in CamStockEdge's
  // (mitcad#2569),
  // under the toolpaths, the part seen and picked through it; never
  // picked; set aside while Simulate's stock (setCamStock) is shown and
  // back when that clears. An empty stock clears it. Logs "CAM uncut
  // stock: …" (with ", under the cut stock" while set aside) when that
  // changes.
  void setCamUncutStock(const cam::UncutStock& stock);
  // Simulate's section (I8, view/CamStockOverlay.cpp, cam::stockSection):
  // the view cut at the plane through `point` keeping the side `kept`
  // points to (the stock, the bodies, the table and the fixtures; never
  // the tool, the toolpaths, the work zeros or the face), and the cut
  // face of the stock drawn in it: the material over the part in the
  // stock's colour, the part in SectionCap's, the part cut into in
  // CamGouge's, outlined. None (`kept` empty) takes the cut away. Logs
  // "CAM section face: …" when it changes.
  void setCamSection(const std::optional<std::pair<std::array<double, 3>, std::array<double, 3>>>& kept,
                     const cam::SectionMesh& face);
  // The setups' work zeros (cam::workZeroOf): X and Z arrows (X, Y and Z
  // on a mill) at each, the same size on the screen at any zoom, over the
  // bodies, never picked.
  void setCamWorkZeros(const std::vector<cam::WorkZero>& zeros);
  // Simulation results (mitcad#1335, view/SimulationResultsOverlay.cpp):
  // the outside of a study's results mesh, deformed, coloured by the
  // shown quantity from SimulationLow through SimulationMid to
  // SimulationHigh, over the bodies; never picked. An empty mesh clears
  // it. Logs "Simulation results overlay: …" when it changes.
  void setSimulationResults(const simulate::ResultsMesh& mesh);
  // The results in the view as they are drawn now, a moving shape's picture
  // too; an empty mesh without any.
  const simulate::ResultsMesh& simulationResults() const;
  // What is read under the pointer on the shown results (mitcad#8205,
  // view/SimulationReadingOverlay.cpp): `reader` gives the nodes of the element a
  // triangle of them is of, none where nothing can be read now. The node
  // nearest the pointer is marked with its values; nothing is picked. Logs
  // "Simulation reading: …" when it changes.
  using SimulationReader =
      std::function<std::shared_ptr<const simulate::ElementReading>(const simulate::ResultsMesh&, int triangle)>;
  void setSimulationReader(SimulationReader reader);
  // A picture of the view for a study's report (mitcad#6974,
  // simulate/ReportPicture.hpp) with `mesh` in the shown results' place: its
  // surface with and without its lines, the lines, the labels and the color
  // bar as `include` places it. The view is as before after it. Empty when the
  // view cannot render one.
  simulate::ReportPicture simulationReportPicture(const simulate::ResultsMesh& mesh,
                                                  const simulate::ReportInclude& include, const QSize& size);
  // What a flow study draws beside its colored bodies, or alone (mitcad#6074,
  // view/FlowSceneOverlay.cpp): the mesh's `scene`, over the bodies, never
  // picked. Called by setSimulationResults. Logs "Simulation scene: …" when
  // it changes.
  void setFlowScene(const simulate::ResultsMesh& mesh);
  // What of its lines is made for the camera at rest (mitcad#8145): the
  // arrowheads, as large and as far apart in the view at any zoom. Does nothing
  // while neither the scene nor the camera changed. Logs "Simulation
  // arrowheads: …" when it changes.
  void placeFlowHeads();
  // The same drawn at once, for a panel that shows a scene of its own over
  // the bodies or gives the results theirs back (mitcad#6073).
  void showFlowScene(const simulate::ResultsMesh& mesh);
  // A simulation study's glyphs (mitcad#3881, view/SimulationGlyphsOverlay.cpp):
  // its supports' symbols and edges in SimulationSupport, its loads'
  // arrows and pressure hatching in SimulationLoad, its contacts' sides
  // tinted in SimulationContactA and SimulationContactB, over the bodies;
  // never picked, hidden while results are shown unless `overResults` (a
  // panel's support or load before its OK, mitcad#6728). An empty set
  // clears them. Logs "Simulation glyphs: …" when the study's own change.
  void setSimulationGlyphs(const simulate::GlyphSet& glyphs, bool overResults = false);
  // Whether the glyphs are drawn as lit cones and shafts instead of lines
  // (mitcad#6728, Preferences' Simulation Glyphs); those shown are drawn
  // again. Logs "Simulation glyphs drawn: shaded" (or lines).
  void setSimulationGlyphsShaded(bool shaded);
  // An airflow study's vortices and moving dots (mitcad#6076,
  // view/AirflowOverlay.cpp), the results' `airflow` part: set after
  // setSimulationResults, over the bodies, never picked; none without one.
  // Logs "Simulation airflow picture: …" when they change. The dots, three
  // numbers each, are given anew for each frame while they move; such a frame
  // draws them over the scene the view keeps.
  void setAirflowPicture(const simulate::ResultsMesh& mesh);
  void setAirflowDots(const std::vector<float>& dots);
  // Show Build Volume (mitcad#640, view/BuildVolume.cpp): the design
  // printer's bed and printable height as lines, and the boxes of the bodies
  // that do not fit in the warning's colour for the view's background
  // (mitcad#1041); not pickable. Null shapes clear them.
  void setBuildVolume(const TopoDS_Shape& frame, const TopoDS_Shape& outside);
  // Plates… (mitcad#1050, files/MainWindowPlates.cpp): the chosen print
  // plate drawn beside the design, its bed's outline in the print bed's
  // colour and its bodies where the plate puts them, shaded in the
  // bodies' colour; never picked. Null shapes clear them.
  void setPlateView(const TopoDS_Shape& bed, const TopoDS_Shape& bodies);
  // Image references (mitcad#782, view/ImageReferenceView.cpp): each image
  // of `shown` drawn on its plane by its corners, see-through by its
  // opacity, hidden behind the bodies or, `through`, over them; never
  // picked. The nearer covers the farther, in any order of `shown`
  // (mitcad#8110). The pictures come by their digest from `images` (one
  // missing is not drawn). Logs "Image references drawn: …" when it changes.
  void setImageReferences(const std::vector<ImageReferenceShown>& shown, const QHash<QString, QImage>& images);
  // Point clouds (mitcad#2240, view/PointCloudView.cpp): each cloud drawn
  // as points, depth-tested with the bodies, in its file's colours or the
  // neutral grey; never picked. Logs "Point clouds drawn: …" when it
  // changes.
  void setPointClouds(const std::vector<PointCloudDrawn>& clouds);
  // For UI tests only (mitcad#3761, the view-point-size step): the marker
  // size handed to OCCT for every shown point cloud, in framebuffer
  // (device) pixels, below Point Cloud Display's one-pixel floor too; 0
  // gives each cloud its own size again. Returns what the renderer was
  // given and what the GL context reports of point sizes, for the log.
  // Below 0 the clouds are not drawn (a picture of what is behind them).
  QString setTestPointSize(double size);
  // Decals (mitcad#2244, view/DecalView.cpp): each decal of `shown` drawn
  // on its face by its grid, lit as the face is, with the image's alpha
  // times its opacity, hidden where the bodies hide it; never picked (a
  // click picks its face). The pictures come by their digest from
  // `images` (one missing is not drawn). Logs "Decals drawn: …" when it
  // changes. The renderer takes what is drawn (drawnDecals).
  void setDecals(const std::vector<DecalShown>& shown, const QHash<QString, QImage>& images);
  const std::vector<DecalShown>& drawnDecals() const { return m_drawnDecals; }
  const QHash<QString, QImage>& drawnDecalImages() const { return m_drawnDecalImages; }
  // The Center of Mass marker (mitcad#1094, view/CenterOfMassView.cpp): a
  // crossed circle of constant size on screen at `at` (design coordinates,
  // mm), drawn over the bodies and never picked, in the colors of the
  // view's background (drawn again when it turns from light to dark or
  // back); `tip` is its tooltip when the pointer rests on it. None takes it
  // away. Logs "Center of Mass drawn: x, y, z on a light|dark background"
  // or "Center of Mass drawn: none" when that changes.
  void setCenterOfMass(const std::optional<gp_Pnt>& at, const QString& tip);
  // Annotations (mitcad#649, mitcad#702; view/MeasurementOverlay.cpp): the
  // shown ones drawn in their planes (MeasurementOverlay), in their colours
  // over the halo tone; logs "Annotations drawn: …" when that changes and
  // their labels' and lines' places when those change.
  void setMeasurements(const std::vector<MeasurementDisplay>& measurements);
  const std::vector<MeasurementDisplay>& measurements() const { return m_measurements; }
  // A panel's preview of the annotation its Add makes (mitcad#1097): drawn
  // dimmed over the shown ones, never picked, left out of snapshots and
  // pictures; none when empty. Logs "Annotation preview drawn: <name> =
  // <label>" (or "none") when it changes and "Annotation preview label
  // <name> at x,y" with the others' places.
  void setMeasurementPreview(const std::vector<MeasurementDisplay>& preview);
  const std::vector<MeasurementDisplay>& measurementPreview() const { return m_measurementPreview; }
  // Measure's live readout (mitcad#3551, view/MeasureReadoutOverlay.hpp):
  // the components' lines, the marks "1" and "2" and the callouts over the
  // view while Measure shows a result; an empty readout takes it away, and
  // so does setPreview, as it takes the guide beside the preview away (the
  // session sets it again after the preview). `actions` tells the panel the
  // row the pointer is over in the view.
  void setMeasureReadout(const MeasureReadout& readout, MeasureReadoutActions actions);
  // The panel row the pointer is over (empty: none): its line or callout
  // row drawn hovered.
  void setMeasureReadoutHovered(const QString& key);
  // Show Δx Δy Δz in the View: the components' lines and callouts.
  void setMeasureComponentsShown(bool shown);
  // Where the readout's callouts are placed: the part of the view the
  // floating cards leave free.
  QRectF readoutArea() const;
  // What the readout's callouts keep clear of (mitcad#5504, widget pixels):
  // the orientation cube's corner, the view's own shown buttons and labels
  // (its Home, Pan and Zoom controls, the arrows, the watermark; not the
  // overlays as large as the view) and the cards over it.
  std::vector<QRectF> readoutObstacles() const;
  // What the readout's callouts keep off where they can (mitcad#5664,
  // widget pixels): the outlines of the bodies the view shows (not the
  // ghosts), each the hull of its box's corners on the screen; none of
  // the bodies outside the view.
  std::vector<QPolygonF> readoutBodies() const;
  // For UI tests: "Annotation label <name> at x,y" and "Annotation line
  // <name> at x,y" in the window's coordinates, when they changed since
  // last logged; after setMeasurements and whenever the view's size or the
  // camera moved them (MeasurementOverlay::follow).
  void logAnnotationPlaces();
  // Annotations in the view (mitcad#702, view/MeasurementOverlay.cpp):
  // their texts and dimension lines take the mouse where they are drawn
  // (clicks elsewhere reach the model). A click selects one, a drag of its
  // text or its line moves it (in millimetres along its plane's axes), a
  // double-click opens it, a right click asks for its menu.
  struct AnnotationActions {
    // Whether they take the mouse now: not while a command takes picks or
    // a sketch is edited.
    std::function<bool()> active;
    std::function<void(const QString& name)> clicked;
    std::function<void(const QString& name)> opened;
    std::function<void(const QString& name, const QPoint& global)> menu;
    std::function<void(const QString& name, bool line, double alongX, double alongY)> moved;
  };
  void setAnnotationActions(AnnotationActions actions) { m_annotationActions = std::move(actions); }
  const AnnotationActions& annotationActions() const { return m_annotationActions; }
  // The annotations drawn highlighted (rows selected in the Annotations
  // window).
  void setHighlightedAnnotations(const QStringList& names);
  const QStringList& highlightedAnnotations() const { return m_highlightedAnnotations; }
  // The view's own cursor again (after an annotation's hand).
  void restoreCursor() { updateCursor(false); }
  // A snapshot of the view (mitcad#649, view/Snapshot.cpp): the bodies as
  // the view shows them rendered offscreen at `size` (OCCT's ToPixMap;
  // the view's aspect for a sharp picture of its contents), without the
  // orientation cube, the background left out (`transparent`: an alpha
  // channel, worked out from a render over black and one over white) and
  // the shown measurements drawn over it at the picture's scale. Null when
  // the view cannot render one. Only while no model job runs.
  // `group`: only the shown annotations of that group (mitcad#702); all
  // shown ones when empty.
  QImage snapshot(const QSize& size, bool transparent, bool withMeasurements, const QString& group = QString());
  // The view's frame when it is not on the screen (another design's tab in
  // front, its window minimized; mitcad#6143), where grabFramebuffer() gives
  // a black or old one: a snapshot at the view's own size in device pixels,
  // with its measurements and the drawings it draws itself (sketch mode's
  // overlay, shown dimensions), without the orientation cube and the
  // widgets over the view. Null and only while no model job runs, as
  // snapshot().
  QImage offscreenFrame();
  // The same picture, without annotations, through `camera` instead of the
  // view's (Export Turntable's frames, mitcad#2523, view/Snapshot.cpp); the
  // view's own camera is back after it. `direction`, when given, gets the
  // direction of the camera the view rendered with.
  QImage snapshotFrom(const occ::handle<Graphic3d_Camera>& camera, const QSize& size, gp_Dir* direction = nullptr);
  // Multiple Viewports (mitcad#7663, view/ViewPanes.hpp,
  // view/ViewPaneCameras.cpp): the view lies over one of four panes and
  // moves between them. Before it leaves a pane, what the pointer began there
  // is ended and its camera taken; over the next one it shows that pane's.
  // While it is in panes the projection chosen is the pane's, no preference
  // (ViewController::setProjection).
  PaneCamera takePaneCamera();
  void showPaneCamera(const PaneCamera& pane);
  // A camera along `direction` fitted to what is shown, at the view's size
  // and beside the cards over it.
  PaneCamera paneCameraAlong(const gp_Dir& direction, const gp_Dir& up, bool perspective);
  // The scene by a pane's camera, `size` in view pixels.
  QImage panePicture(const PaneCamera& pane, const QSize& size);
  void setInPanes(bool on) { m_inPanes = on; }
  bool inPanes() const { return m_inPanes; }
  // A CAM setup's picture for its setup sheet (setup sheets SS4,
  // view/Snapshot.cpp): the view as shown through `camera` at `size`, the
  // toolpaths and Simulate's tool left out for it, over white; the view's
  // camera and toolpaths are back after it. Null when the view cannot
  // render one.
  QImage camSetupPicture(const occ::handle<Graphic3d_Camera>& camera, const QSize& size);
  // The view's `source` (widget pixels, inside the view) rendered `zoom`
  // times as large at the same camera (mitcad#3544, view/Snapshot.cpp: a
  // tile of the view as OCCT would render it at `zoom` times its size, so
  // that points close together on the screen lie further apart while lines
  // and markers keep their widths), without the orientation cube and the
  // drawings over the view; its device pixel ratio the view's. Null when
  // the view cannot render one. `drawn`, where given, gets the part of the
  // view the picture shows (widget pixels): `source` with its sides on the
  // device pixels of the enlarged view, as the tile is rendered (mitcad#3738:
  // at a device pixel ratio such as 1.25 the rounding moved the picture by
  // up to half a pixel against marks placed by `source`).
  QImage closeUpPicture(const QRectF& source, double zoom, QRectF* drawn = nullptr);
  // A library component's preview (mitcad#5612, view/LibraryPreview.cpp):
  // what Publish to Library takes "With an image of the view as its
  // preview". The bodies shown, from the view's direction, fitted
  // (framedBodiesBox) in a square of kLibraryPreviewSide pixels, on a transparent background
  // (snapshot()), without what only the view has: the orientation cube,
  // the grid, the origin and construction geometry, sketches, highlights,
  // hover marks and previews. Logged "Library preview <w> x <h>: the bodies
  // at x0,y0 to x1,y1 (<n> overlays left out)", the part of the picture
  // that is not transparent. Null when no body is shown or the view cannot
  // render one.
  static constexpr int kLibraryPreviewSide = 512;
  QImage libraryPreview();

  // The camera (named views, U5).
  CameraState camera() const;
  // The camera after a pending animation/fit, without applying either.
  CameraState pendingCamera() const;
  // Moves the camera there, smoothly when the navigation settings say so.
  // A camera with orthographicFaces turns Perspective with Orthographic
  // Faces on (its projection then follows the direction), one without it
  // off, as its projection is the camera's.
  void setCamera(const CameraState& camera);
  // The view for a pick on a component and back (mitcad#7326: Mount
  // Component's Mount Face; view/PickFaceView.hpp, view/PickFaceGlide.cpp).
  // showForPick glides there as Look At does: the camera towards `toCamera`
  // from `box` with `up` up, the box filling `share` of the part of the
  // view the panels leave free; false, nothing moved, for a void box. A
  // panel that opens or grows or a view resized is followed until all has
  // settled (pickSettled) or the user presses in the view. The user's own
  // orbit, pan or zoom stops the glide. returnFromPick glides
  // back to `camera`. A click whose press or release falls in either glide
  // picks nothing, as what is under the pointer moves (logged "Click during
  // the view's glide: nothing picked"); glidesForPick says one runs.
  bool showForPick(const gp_Dir& toCamera, const gp_Dir& up, const Bnd_Box& box, double share);
  void returnFromPick(const CameraState& camera);
  bool glidesForPick() const;
  // Orthographic or perspective (Perspective with Orthographic Faces off).
  void setPerspective(bool perspective);
  // The camera's projection (mitcad#2473): Perspective with Orthographic
  // Faces makes it orthographic at once while it looks along a face
  // direction, the height at the target kept, and then before every frame
  // as the camera moves; an animation that turns the view off a face runs
  // in perspective. While Anaglyph 3D is on the camera stays a stereo one
  // and this is the projection it goes back to. A 3D mouse motion keeps it
  // perspective until it rests (Fly and Camera work as in Perspective).
  void setCameraProjection(CameraProjection projection);
  CameraProjection cameraProjection() const;
  bool isPerspective() const override;
  // The model width and height the view spans at the target, mm, along the
  // view's horizontal and vertical (the camera's ViewDimensions() X and Y;
  // in perspective at the target's depth): the 2D sketch editor's viewport
  // size (mitcad#3234).
  QSizeF visibleSize() const override;
  // The orientation cube's projection (mitcad#774); its size and place in
  // the corner are the same in each. Follow the View (mitcad#2641) draws
  // it as Perspective while the camera is a perspective one and as
  // Orthographic while it is an orthographic one (cubeInPerspective).
  // Logs "Orientation cube projection …"
  // and the cube's places and outline again.
  void setCubeProjection(CubeProjection projection);
  CubeProjection cubeProjection() const { return m_cubeProjection; }
  // Anaglyph 3D (mitcad#1449): the view drawn for red/cyan glasses through
  // OCCT's stereo camera (Graphic3d_Camera::Projection_Stereo) and its
  // anaglyph stereo mode (Graphic3d_RenderingParams, red/cyan optimized).
  // On, the camera is a stereo one, so in perspective; off, it is in the
  // projection it had before, or the one setPerspective or setCamera chose
  // meanwhile. Picking, highlights, handles and the orientation cube go on
  // with the camera's middle eye (OCCT's mono projection). Logs "Anaglyph
  // 3D on: stereo camera, red/cyan, stereo depth 5 %, convergence 100 %"
  // or "Anaglyph 3D off: perspective camera" from what the view does.
  void setAnaglyph(bool on);
  bool anaglyph() const { return m_anaglyph; }
  // The camera is a stereo one drawn as a red/cyan anaglyph.
  bool isStereo() const;
  // Anaglyph 3D's stereo depth, the eyes' separation as a share of the
  // focus distance (OCCT's relative IOD), and its convergence, the focus
  // distance where things lie in the screen's plane as a share of the
  // distance from the eye to the camera's centre (OCCT's relative ZFocus).
  // Applied at once while Anaglyph 3D is on; logs "Anaglyph 3D: stereo
  // depth 5 %, convergence 100 %" when they change.
  void setStereoParameters(double depth, double convergence);
  // The focal lengths (mitcad#1717), mm as on a 35 mm frame: the
  // perspective camera's and Anaglyph 3D's. The camera's field of view is
  // the one in force, 2 atan(12 mm / f) (view/CameraHeight.hpp): Anaglyph
  // 3D's while it is on, otherwise the perspective one. A change keeps the
  // height the view shows at the target (the eye moves along the view
  // direction). Logs "View: focal length 35 mm, anaglyph focal length
  // 50 mm" when they change.
  void setFocalLengths(double perspective, double anaglyph);
  // The focal length of the camera's field of view, mm.
  double focalLength() const;
  // Looks along `direction` (from the eye to the model) with `up` upwards,
  // fitted, smoothly when the navigation settings say so (standard views,
  // the orientation cube's home).
  void turnTo(const gp_Dir& direction, const gp_Dir& up);
  // turnTo straight onto a face (the six standard face views, Look At;
  // mitcad#2684): fitted as turnTo, or, with Keep zoom on cube turns and
  // face views (NavigationSettings::keepZoomOnFaces), turned about the
  // camera's target at the height the view shows there, without a fit; logs
  // "View turn keeps the zoom" then. The orientation cube's faces, edges and
  // corners follow the same choice (fitCubeTurn, mitcad#3096).
  void turnToFace(const gp_Dir& direction, const gp_Dir& up);
  // The home view: the document's (setHome) or the default view, a few
  // degrees off the isometric one (view/DefaultView.hpp, mitcad#1698),
  // fitted.
  void goHome();
  void setHome(const std::optional<CameraState>& home) { m_home = home; }
  // A design read from a file was installed (MainWindow::installDocument,
  // mitcad#2671, GitHub mitcad/Mitcad#763): the view goes at once, without
  // a glide, to the document's home view (setHome) as goHome would, and the
  // fits waiting for the next frame or for the design's first bodies are
  // dropped, so that the first frame and the ones after it stay there.
  // Logs "View: opened at the design's home view". False, and nothing
  // changed, without a home view or with one that makes no view: the
  // caller fits the design then.
  bool openAtHome();
  // The orientation cube's corner of the view (widget pixels) at the cube's
  // size: the square its arrows and the home button stay in (190 at
  // 100 %), and its centre's distance from the corner (100 at 100 %).
  int cubeAreaSize() const { return cubeScaled(kCubeAreaBase); }
  int cubeOffset() const { return cubeScaled(kCubeOffsetBase); }
  // How far down from its square's top the cube's corner reaches (widget
  // pixels, mitcad#5669): the square, or lower, as far as the cube's axis
  // triad reaches below the cube's middle whichever way the view turns
  // (viewCubeAxesReach: 209 at 100 % against the square's 190). The
  // Floating layout starts the upper right cards there, so that no card
  // covers the triad's ends and letters. 0 while the cube is hidden.
  int cubeCornerDepth() const;
  // The boxes of the axis triad's letters X, Y and Z as the camera shows
  // them now (widget pixels; mitcad#5669): each a square of the letters'
  // height above and right of the point it is written at. None while the
  // cube is hidden.
  std::vector<std::pair<QString, QRectF>> cubeAxisLetterBoxes() const;
  // The orientation cube's size in percent (mitcad#2071, GitHub
  // mitcad/Mitcad#447, `view/cubeSize`): 75, 100 (the default), 125 or 150;
  // any other reads as 100. The whole corner scales by it as one, on top of
  // the device pixel ratio: the cube and its font, its place, cubeArea(),
  // the home button and the arrows with their icons. Logs "Orientation cube
  // size 125 %" and the corner's measures, and emits cubeAreaChanged and
  // overlayInsetsChanged.
  void setCubeScale(int percent);
  int cubeScale() const { return m_cubeScale; }
  static bool isCubeScale(int percent);
  // The height of the orientation cube's face names in percent
  // (mitcad#3131, GitHub mitcad/Mitcad#1075, `view/cubeLabelHeight`): 100
  // (the default, the names as before), 110, 125 or 150; any other reads as
  // 100. The letters are stretched vertically only, centred and within
  // their faces, whatever the cube's size; picking stays as it is. Logs
  // "Orientation cube label height 150 %".
  void setCubeLabelHeight(int percent);
  int cubeLabelHeight() const { return m_cubeLabelHeight; }
  // The orientation cube's style (mitcad#4774, GitHub mitcad/Mitcad#1638,
  // `view/cubeStyle`): Glass (the default) or Plain, one opaque neutral
  // colour with lines along the faces' edges (setViewCubeStyle). Logs
  // "Orientation cube style plain" ("glass").
  void setCubeStyle(CubeStyle style);
  CubeStyle cubeStyle() const { return m_cubeStyle; }
  // A body's shape in the orientation cube's place (mitcad#5825,
  // view/CubeBody.hpp, setViewCubeBody): meshed coarsely from a copy (the
  // shape is not changed), centred, fitted into the cube's place and turned
  // with the camera; its regions pick, hover and turn as the cube's 26
  // faces, edges and corners. Drawn in `colors` (mitcad#6379: its
  // appearance's, and the faces' own by geometry::Shape's face index). The
  // same shape again (IsEqual) is not meshed again: other colours alone
  // only redraw it. False, and nothing changes, for a null shape or one
  // with nothing to draw.
  // `placement` is where the body's occurrence places it (mitcad#5886): the
  // shape, in its component's coordinates, is turned by it into the
  // design's axes (cubeBodyMesh); a changed turn meshes it again, a changed
  // translation alone does not.
  // Logs, when they change: "Orientation cube body: <n> triangles, <m>
  // directions" and "Orientation cube body extent: x 0.87, y 0.44, z 0.22",
  // how far the fitted body reaches from its middle along the design's
  // axes, or "Orientation cube body: none (the cube)"; "Orientation cube
  // body colours: <n>", how many distinct colours are drawn; then the
  // cube's places with MITCAD_LOG_ORIENTATION_CUBE set.
  bool setCubeBody(const TopoDS_Shape& shape, const gp_Trsf& placement = gp_Trsf(),
                   const CubeBodyColors& colors = CubeBodyColors());
  // A body fitted before in the cube's place (mitcad#6379: the copy kept for
  // every design, view/CubeBodyKeep.hpp), or the standard cube with null.
  // The mesh shown already is not drawn again.
  void showCubeBody(std::shared_ptr<const CubeBodyMesh> mesh, const CubeBodyColors& colors);
  // The body shown, null for the cube.
  const std::shared_ptr<const CubeBodyMesh>& cubeBodyShown() const { return m_cubeBodyMesh; }
  bool cubeShowsBody() const;
  // Whether the orientation cube's corner is shown (mitcad#5428,
  // `view/orientationCube`, OcctViewerCubePlace.cpp): on by default. Off,
  // the cube is taken out of the view and its Home button, arrows (the
  // native ones too), Pan and Zoom controls and handle are hidden, with no
  // hover, press or keyboard focus left on them; cubeArea(),
  // overlayCubeArea() and movedCubeArea() are empty, so the cards, the
  // watermark and the sketch overlay use the corner. On again, the cube is
  // back at its place, size and style. Logs "Orientation cube shown" or
  // "... hidden" and emits cubeAreaChanged and overlayInsetsChanged.
  // In a pane of Multiple Viewports whose room it would take (the square is
  // more than a quarter of the pane) the cube is hidden all the same, so
  // that it covers no sketch geometry there, and back when there is room
  // (updateCubeShown, mitcad#7663).
  void setCubeShown(bool shown);
  bool cubeShown() const { return m_cubeShown; }
  bool cubeWanted() const { return m_cubeWanted; } // setCubeShown's last
  // After the view's size, the cube's or the panes changed.
  void updateCubeShown();
  // The part of the view that is free for its own overlays (the orientation
  // cube, its arrows and the home button): the widget less these margins.
  // Floating chrome lays cards over the view and keeps these overlays out
  // from under them; the picking of the cube follows. Logs "View overlay
  // insets" when it changes.
  void setOverlayInsets(const QMargins& insets) { setOverlayInsets(insets, insets); }
  // As above, with the orientation cube's own corner (its top and right
  // margins; mitcad#2872): the Floating layout nests the cube beside the
  // toolbar panel's groups, above the free area's top, while the other
  // overlays keep the free area below the rows. The cube, its arrows, the
  // home button and cubeArea() follow `cube`. Logged as "View overlay
  // insets l t r b" with ", cube t r" while it differs.
  void setOverlayInsets(const QMargins& insets, const QMargins& cube);
  // AppKit provides the general view controls in its native toolbar, and
  // the orientation cube's arrows as its own buttons over the view.
  void setNativeControls(bool native);
  // The orientation cube's arrows for a frontend with native controls:
  // each one's id (pressCubeArrow), tooltip, SF Symbol and place in the
  // widget, as the Qt arrows would show; none while the view is not face
  // on. cubeArrowsChanged follows a change.
  struct CubeArrow {
    QString id;
    QString toolTip;
    QString symbol;
    QRect geometry;
    bool operator==(const CubeArrow& other) const {
      return id == other.id && toolTip == other.toolTip && symbol == other.symbol && geometry == other.geometry;
    }
  };
  const std::vector<CubeArrow>& shownCubeArrows() const { return m_shownCubeArrows; }
  // A click on the cube's arrow `id` (up, down, left, right, cw, ccw).
  void pressCubeArrow(const QString& id);
  QMargins overlayInsets() const override { return m_overlayInsets; }

  // The height the message band takes at the free area's bottom once a
  // message shows, 0 while one does: what is not to move as hints come and
  // fade keeps off it too (the results' legend, mitcad#8158). Set before the
  // insets, whose signal says so.
  void setMessageRow(int height) { m_messageRow = height; }
  int messageRow() const { return m_messageRow; }
  // The width that the sketch's badge takes at the bottom left, from the
  // view's left edge to the right edge of the badge and the pointer's place
  // above it (0: none; right of a card along the left edge when it keeps
  // clear of one, mitcad#1756), so that the floating status pill keeps
  // clear of it.
  void setBadgeWidth(int width) override;
  int badgeWidth() const { return m_badgeWidth; }
  // Parts of the view that panels float over (widget pixels): the places
  // that logs and tests offer for clicking (picks, the datum planes) avoid
  // them, and the view itself is not picked there.
  void setCoveredRects(const std::vector<QRect>& rects);
  bool isCovered(const QPointF& position) const;
  // Whether a card over the view (setCoveredRects, setTopCards) lies over a
  // widget position: a click there reaches the card.
  bool isUnderCard(const QPointF& position) const;
  // The part of the view no panel floats over (widget pixels; the whole
  // view in the Docked layout): a 3D sketch's badges keep inside it
  // (mitcad#1592).
  QRectF uncoveredArea() const override { return freeArea(); }
  // Where the box a fit frames (the shown objects', without the orientation
  // cube) is on the view now: its corners' bounds, widget pixels; empty
  // when nothing is shown (tests, mitcad#2684).
  QRectF fittedScreenBox() const;
  // The value boxes of a command's handles (mitcad#656, widget pixels):
  // a click there edits a value, so they count as covered too.
  void setHandleBoxes(const std::vector<QRect>& boxes) { m_handleBoxes = boxes; }
  // Where a command's handles take the mouse (mitcad#1105): within `reach`
  // pixels of `line` (widget pixels; a single point for a knob). A press
  // there stays with the handle, even without a drag, so these places
  // count as covered too: the places offered for picks avoid them and the
  // view is not picked there. Only while `owner` (the overlay that draws
  // the handles) exists; a null owner clears them.
  struct HandleArea {
    QPolygonF line;
    double reach = 0.0;
  };
  void setHandleAreas(const QObject* owner, std::vector<HandleArea> areas) {
    m_handleAreasOwner = owner;
    m_handleAreas = owner != nullptr ? std::move(areas) : std::vector<HandleArea>();
  }
  // Clears the areas only while `owner` set them (a construction plane's
  // resize handles hidden, mitcad#1748, leave a command's in place).
  void clearHandleAreas(const QObject* owner) {
    if (m_handleAreasOwner == owner) {
      setHandleAreas(nullptr, {});
    }
  }
  // The panels floating over the view and the cards at its top (widget
  // pixels): what the handles' value boxes keep out of (mitcad#656).
  std::vector<QRect> coveredRects() const override {
    std::vector<QRect> all = m_covered;
    all.insert(all.end(), m_topCards.begin(), m_topCards.end());
    if (!m_tabsRect.isEmpty()) {
      all.push_back(m_tabsRect);
    }
    return all;
  }
  // The tabs beside a command's card (PanelTabRail, widget pixels), one of
  // the panels over the view; empty: none.
  void setTabsRect(const QRect& rect) {
    if (rect != m_tabsRect) {
      m_tabsRect = rect;
      emit coveredChanged();
    }
  }
  // The cards floating at the top of the view (mitcad#425: the title card and
  // the toolbar's group cards) and the bottom of their rows (widget
  // pixels; 0: none): the free area starts below them, and the view is not
  // picked inside a card's own rectangle, but is between the cards.
  void setTopCards(const std::vector<QRect>& cards, int bottom);
  int topCardsBottom() const override { return m_topCardsBottom; }
  // The whole rectangles of the cards floating over the view (widget
  // pixels; mitcad#5568): a bare card's too (the Browser's Rows
  // background), which covers less (setCoveredRects). The view's hint
  // keeps clear of them; coveredChanged when they change.
  void setCardSlots(const std::vector<QRect>& cards);
  const std::vector<QRect>& cardSlots() const { return m_cardSlots; }
  // The cube's area in widget pixels, with the insets applied.
  QRect overlayCubeArea() const { return cubeArea().toRect(); }
  // Whether a point of the widget is on the orientation cube.
  bool isOnOrientationCube(const QPointF& position) override;
  // A left press on the cube (or its drag) is in progress: sketch mode
  // leaves the mouse to the view.
  bool cubeInteraction() const override { return m_cubePress || m_cubeMove.has_value(); }
  // The orientation cube's place (mitcad#3347, view/CubePlace.hpp): an
  // anchor corner of the free area and an offset from it, the default the
  // upper right with 0, 0 (the corner as the layouts always placed it,
  // setOverlayInsets' cube insets). Each 3D view reads the saved place when
  // it is made and follows CubePlaceNotifier; a drag of the corner's handle,
  // or a left drag on the corner with Space held, moves the corner and saves
  // the place where it is dropped. Logs "Orientation cube place: <anchor>
  // <dx>,<dy>; shown at x,y wxh" (window coordinates), with " (clamped)",
  // " (moved off <card>)" or " (no room)", when the shown square changes.
  void setCubePlace(const CubePlace& place);
  const CubePlace& cubePlace() const { return m_cubePlace; }
  // The part of the view the cube's corner may take while it is not at the
  // default place, and the cards it keeps off (widget pixels, mitcad#3347):
  // the Floating layout gives it below the rows, above the bottom cards and
  // inside the right edge's panels; without one (the Docked layout) the
  // whole view.
  void setCubeRoom(const QRect& room, std::vector<CubeCard> cards);
  QRect cubeRoom() const;
  // Where the sketch's badge block is drawn (widget pixels; empty: none):
  // a moved cube keeps off it (mitcad#3347).
  void setBadgeArea(const QRect& area) override;
  // The corner's square while it is not at the default place (empty at the
  // default place): the view's hint and the rendered view's message keep
  // below it (mitcad#3347).
  QRect movedCubeArea() const;
  // The orientation cube's corner and the controls shown with it (widget
  // pixels; none while the cube is hidden): the cube's square, its Home
  // button and its Pan and Zoom controls where shown, and the arrows' spots
  // (shown or not, so that it does not change as the view turns). A
  // command's view hint keeps clear of them (mitcad#5568).
  std::vector<QRect> cubeControlRects() const;
  // Where the sketch's badge block is drawn now (setBadgeArea; empty: none).
  // The version watermark keeps clear of it (mitcad#5568).
  QRect badgeArea() const { return m_badgeArea; }
  // How the place resolves now: clamped into the free area, moved off a
  // card, or no room (the default place shown).
  CubePlacement cubePlacement() const { return resolvedCubePlacement(); }
  // The handle that moves the corner (shown while the pointer is over the
  // corner and during a move): the view's last Tab stop, after homeButton.
  QWidget* cubeHandle() const;
  // The cube's Home button: the first Tab stop after the view (mitcad#3453).
  QWidget* homeButton() const;
  // A move of the corner is under way (its handle or Space held).
  bool cubeMoving() const { return m_cubeMove.has_value(); }
  // A frame is being drawn: the view handles its events (picks) meanwhile,
  // and nothing may compute the model then (P7, MainWindow::runJob).
  bool isPainting() const { return m_painting; }

  // What a setBodies() call shows (mitcad#3568). Design: the design as it
  // is, after a change to it or to which bodies are shown; any change ends
  // View › Turntable, whose axis went through the bodies shown before.
  // PlaybackPose: the same design in a pose that a playback shows for a
  // moment (Animate Joint's frames, the panel's Animate, a Motion Study's
  // and an exploded view's playback) or the pose it had shown again after
  // one: View › Turntable turns on about the axis it began with, and the
  // first such call in a turn logs "View turntable: turns on while a
  // playback poses the bodies, at <angle> deg".
  enum class BodiesUpdate { Design, PlaybackPose };
  // Replaces the bodies, keyed by their uids (F2.b0). Inside a long step
  // that lets the event loop turn (an open, mitcad#5372, BusyTurns.hpp) the
  // loop may turn after a body drawn; a list given meanwhile is drawn right
  // after the current one, not inside it.
  void setBodies(const std::vector<BodyDisplay>& bodies, BodiesUpdate update = BodiesUpdate::Design);
  // The bodies of `base` with those of `moved` placed elsewhere
  // (mitcad#7018: a frame of a drag, an animation, a motion study). The
  // first frame is a whole setBodies(); the next ones, while the view shows
  // the last one, place only the bodies that moved now or in it.
  using BodyPoses = PoseBase<BodyDisplay>;
  void poseBodies(const BodyPoses& base, const BodyPoses::Moved& moved, BodiesUpdate update);
  // While a command whose result has bodies computes (MainWindow::waitForJob)
  // and the view has drawn none yet (mitcad#6088): one frame with a sample
  // body out of sight, in the look a design's bodies get, so that what the
  // graphics driver makes at a look's first use (its shader programs) is
  // made while the command computes and not after it. Once per view.
  void prepareBodyLook();
  // While one lives, every setBodies() call is a PlaybackPose (mitcad#3568:
  // a command panel set aside while its Animate plays draws the design as
  // it is in its place, from code that does not know why).
  class PlaybackPoses {
  public:
    explicit PlaybackPoses(OcctViewer& viewer) : m_viewer(viewer) { ++m_viewer.m_playbackPoses; }
    ~PlaybackPoses() { --m_viewer.m_playbackPoses; }
    PlaybackPoses(const PlaybackPoses&) = delete;
    PlaybackPoses& operator=(const PlaybackPoses&) = delete;

  private:
    OcctViewer& m_viewer;
  };
  // A design is installed: the first design bodies setBodies() brings into
  // an empty view are fitted, once (mitcad#467; view/FirstBodiesFit.hpp),
  // not the bodies shown again after the user hid every one.
  void expectFirstBodies() { m_firstFit.arm(); }
  // The bodies shown (setBodies), without command previews; bodies that
  // setGhosts() draws as ghosts are among them, as given.
  std::vector<BodyDisplay> shownBodies() const;
  // What the view draws the design's bodies in, read from their objects and
  // compared with what each asks for (mitcad#6848; drawnLookFault), for the
  // UI tests' step expect-drawn-looks: a log line of what is asked for
  // alone does not show an object left in another look. Previews and tools
  // are not counted.
  struct DrawnLooks {
    bool shaded = false; // the visual style draws faces in their colors
    int bodies = 0;
    int copies = 0;     // of them, copies drawn instanced
    QStringList looks;  // "F1.b0@O1 finish_steel #cc3333 drawn #cc3333"
    QStringList faults; // "F1.b0@O1 drawn #b0b0b0, not #cc3333"
    QString over;       // drawnOver()
  };
  DrawnLooks drawnLooks() const;
  // For the UI tests of the comparison (mitcad#6848): the objects that draw
  // the design's bodies whose key ("F1.b0@O1") matches are given another
  // color behind their bodies' back, a copy's set's with it. How many
  // bodies matched.
  int stainDrawnLooks(const QRegularExpression& bodies, const QColor& color);
  // How many see-through bodies of a command's preview (BodyDisplay::Style::New)
  // the view draws besides shownBodies() (mitcad#5893).
  int previewBodyCount() const;
  // Occurrences (paths of uids from the root, `O1/O4`) whose bodies, and
  // the bodies of the occurrences inside them, are drawn as ghosts
  // (BodyDisplay::Style::Ghost) instead of normally, now and by later
  // setBodies() calls, until the list changes (mitcad#147: a command picks
  // through them). An entry made by ownBodiesGhost() (framework/
  // ViewGhosts.hpp, mitcad#2027) covers only the bodies its occurrence
  // places directly, not those of the occurrences inside it. Highlights of
  // items in them are not pickable either, so a click goes to what lies
  // behind. Logs "View ghosts: ..." when the list changes (`only O1/O4`
  // for an entry of own bodies).
  void setGhosts(const QStringList& occurrences);
  // What the view draws normally while a component other than the root is
  // active (mitcad#420): the bodies, sketches, profiles and construction
  // items of `occurrences` (the active component's occurrences, paths from
  // the root, `O1/O4`) and of the occurrences inside them, and the items
  // whose owners `normal` names (the sketch being edited, the origin's
  // datums, which are the active component's own). Everything else is an
  // inactive ghost: bodies see-through in their own colour (as setGhosts()
  // draws them), lines, points and planes pale. Unlike setGhosts()' ghosts
  // they stay pickable as references, with the hover and highlights of any
  // item (after the active component's own: setActivePickPriority()); a
  // body that a command ghosts too is drawn once, as the command's
  // ghost. Not `on` (the root active): everything is drawn normally.
  // With `outside` (Edit in Place, mitcad#2353: the assembly around the
  // design edited in place) only those occurrences, and the occurrences
  // inside them, are inactive ghosts and everything else is drawn
  // normally (`occurrences` is not read), whatever Ghost Inactive
  // Components says: context geometry is always faded.
  struct ActiveScope {
    bool on = false;
    QStringList occurrences;
    QStringList normal;
    QString name; // the active component's occurrences, for the log
    QStringList outside;
    // Edit in Place: the occurrence of the assembly around the design, also
    // while a component of the design is active and `outside` is empty. Its
    // inactive bodies keep the ghosts' look (mitcad#8085).
    QString context;
    bool operator==(const ActiveScope& other) const {
      return on == other.on && occurrences == other.occurrences && normal == other.normal && name == other.name &&
             outside == other.outside && context == other.context;
    }
  };
  // Logs "View inactive ghosts: <n> bodies (active <name>)" or "View
  // inactive ghosts: none" when that changes.
  void setActiveScope(const ActiveScope& scope);
  // Preferences' Ghost Inactive Components (`view/ghostInactive`, default
  // on): off draws everything normally whatever the scope.
  void setGhostInactive(bool on);
  // How opaque the inactive bodies are drawn (mitcad#8085,
  // framework/InactiveOpacity.hpp), in percent: Preferences' Global opacity
  // (`view/inactiveOpacity`, 20 by default), and a component's own over it
  // (Individual Opacity…, nullopt: the global one again), for its bodies in
  // every occurrence, until clearIndividualOpacities() (a closed design).
  // The inactive bodies drawn otherwise are drawn again at once. A
  // command's ghosts and the assembly around a design edited in place keep
  // their look. Logs "View inactive opacity: 1 body at 10%, 2 bodies at
  // 65%" or "View inactive opacity: none" when that changes.
  void setInactiveOpacity(int percent);
  void setIndividualOpacity(const QString& component, std::optional<int> percent);
  void clearIndividualOpacities();
  // All of them at once, as inactiveOpacity().individuals() gave them (the
  // assembly shown again after Edit in Place).
  void setIndividualOpacities(const QHash<QString, int>& levels);
  const InactiveOpacity& inactiveOpacity() const { return m_inactiveOpacity; }
  // Preferences' Default transparency (mitcad#3250,
  // view/TransparencyPreference.hpp): how see-through, in percent (5 to 95,
  // 75 by default), the shaded styles draw the faces of the transparent
  // bodies (BodyDisplay::transparent, mitcad#1093); the bodies drawn so are
  // drawn again at once. Logs "View transparent faces: <n> bodies at <p>%"
  // or "View transparent faces: none" when that changes.
  void setTransparentLevel(int percent);
  // How bright the view lights the shaded bodies (mitcad#3285,
  // view/ShadedBrightnessPreference.hpp), in percent of the standard
  // lighting (40 to 100): the ambient and the directional lights of
  // setLighting scaled alike, the view drawn again at once. ViewController gives the dark theme's level
  // from Preferences, 100 in the light theme. Edges, highlights and
  // overlays, which no light changes, keep their colours; the rendered
  // view's exposure is Render Environment's. Logs "View shaded brightness:
  // <p>%" when it changes.
  void setShadedBrightness(int percent);
  int shadedBrightness() const;
  // Preferences' Light sources (mitcad#4698, view/ViewLighting.hpp): the
  // Main light, Backlight and Fill light, directional lights that turn with
  // the camera (each on or off, at its angles, color and intensity), and the
  // Ambient light, all at the shaded brightness above; the view drawn again
  // at once. The balanced defaults until ViewController gives the saved
  // ones. Edges, highlights and overlays, which no light changes, keep their
  // colors; the rendered view keeps Render Environment's lights. Logs "View
  // lighting: <ViewLighting::describe>" when it changes.
  void setLighting(const ViewLighting& lighting);
  const ViewLighting& lighting() const { return m_lighting; }
  // Preferences' Pick the Active Component First (`view/activePickPriority`,
  // default on; mitcad#420): while the scope is on, a click, a command's
  // pick and the hover take the nearest item of the active component under
  // the cursor before nearer items of other components (PickContext.hpp's
  // setPickPriority); where none of its items is under the cursor, the
  // others are taken as usual. Logs "Pick priority: active <name>" when a
  // click took such an item before a nearer other one.
  void setActivePickPriority(bool on);
  // While a placement input takes picks (InputDef::places, mitcad#656):
  // origin and construction planes come behind the bodies, sketches and
  // other items under the cursor (PickContext.hpp's setPickLast), so that
  // a shaft or a face an origin plane runs through is picked rather than
  // the plane in front of it; a plane where nothing else is still is.
  void setPlanesBehind(bool on) { m_planesBehind = on; }
  // While an extent's object takes picks (InputDef::planesByDepth,
  // mitcad#762): planes are never preferred as the active component's
  // (setActivePickPriority), so a face of another component in front of an
  // origin plane is picked; otherwise the order by depth stays.
  void setPlanesByDepth(bool on) { m_planesByDepth = on; }
  // While Create Sketch waits for a plane (mitcad#3231, GitHub
  // mitcad/Mitcad#820): the plane a click would take is marked under the
  // pointer (its whole square in the hover's colour, more opaque than the
  // plane, with a wide outline; drawn as the plane is, at its size on the
  // screen too, in depth with the bodies and not pickable), and a plane
  // that lies behind a face the pick refuses is not taken there, so that
  // neither the hover nor a click goes through that face (the click gives
  // the face's refusal, MainWindow::refusePlanePick). Off, the mark goes.
  // Logs "View plane hover cue: plane xy" and "View plane hover cue: none".
  void setPlanePickCue(bool on);
  // While Create Sketch or Create 3D Sketch waits for a plane (mitcad#4299,
  // GitHub mitcad/Mitcad#1376): the origin planes XY, XZ and YZ a click
  // picks (the root's, or the active component's at its occurrence; not
  // the root's drawn pale then) are drawn over the bodies, see-through in
  // their own colours with their outlines, in a layer of their own without
  // depth (as the sketch regions on offer are, setProfilesFirst), at either
  // size and in either style; their hover and the plane pick cue are drawn
  // there too. A click or the hover inside a plane's drawn square takes the
  // plane before the faces and bodies in front of it (PickContext.hpp's
  // setPickAhead), and setPlanesBehind and setPlanesByDepth do not move
  // them back; construction planes keep their rule. Elsewhere a click takes
  // what it took before; the pick list still lists all by depth. Off, the
  // planes are drawn and picked as before. Logs "View origin planes over
  // the bodies: xy, xz, yz" (the planes drawn in that layer now; "none"
  // while none is shown) or "off" when it changes, also as the datums are
  // drawn anew, and "Pick priority: origin plane <uid> before a nearer
  // item" for a click it decided.
  void setOriginPlanesOver(bool on);
  // Whether `item` is an origin plane drawn over the bodies now
  // (setOriginPlanesOver): a click takes it where it is drawn, whatever
  // lies in front of it.
  bool drawsOriginPlaneOver(const SelectionItem& item) const;
  // While Move/Copy's Origin Point or Target Point takes the picks
  // (InputDef::pickCloseUp, mitcad#3544, GitHub mitcad/Mitcad#1191; `input`
  // names the input, empty when none does; view/PointPickCueView.cpp):
  // the point a click takes under the pointer (a vertex, a construction or
  // sketch point, a circular edge's centre, as the input accepts them) is
  // marked by a compact cue centred on it (PickCloseUp.hpp's
  // paintPointPickCue, in the input's hover colour readable against the
  // background); and a press held still opens, beside the pick list, a
  // close-up twice as large of the area around the pointer at the same
  // camera, with a mark at each point the list offers: the pointer over a
  // mark or a row marks that point in both and in the view, a click on a
  // mark chooses its row. Another input (or none) closes a list that
  // shows a close-up. Logs "View point pick cue: <item> at x,y" and "View
  // point pick cue: none", "Pick close-up at x,y: WxH, 2x of wxh at x,y: n
  // points", one "Pick close-up point <row> <item> [<words>] at x,y" per
  // mark, "Pick close-up shows <row>" (0: none) and "Pick close-up: no
  // room" where none fits beside the list. `facePoints` false: a flat face
  // has no such point (InputDef::pickCloseUpFaces, mitcad#8201).
  void setPointPickCue(const QString& input, bool facePoints = true);
  // With no command (mitcad#1955) and while an input takes openings
  // (InputDef::takesOpenings, mitcad#1927: Patch's edges): a surface body's
  // free edge, which has no name, is picked as a single free edge, by the
  // opening it lies on and its middle (freeEdgeItem), ahead of the face
  // beside it as any edge; elsewhere it cannot be picked.
  void setOpeningEdges(bool on) { m_openingEdges = on; }
  // While an input takes outlines first (InputDef::edgesFirst, AF3b P3):
  // edges and curves are picked within kOutlineEdgeSensitivity of the
  // pointer instead of kEdgeSensitivity, so near an edge on a face the
  // edge wins (PickContext's edges-first order), the face only where no
  // edge is near. Applied when the pick filter is set next
  // (setPickFilter, setPickScope); logs "View edges first: on" / "off"
  // when it changes.
  // Its hover's edges are drawn as wide as the outline picks' own
  // (AF3b P4, hoverEdgeWidth).
  void setEdgesFirst(bool on);
  // While an input puts sketches behind the bodies (InputDef::sketchesBehind,
  // mitcad#869: Measure's Faces, Edges and Vertices): a sketch's curves and
  // points come after the bodies' faces, edges and vertices under the cursor
  // (PickContext.hpp's setPickYield), so that a sketch point on a body's
  // corner or a sketch line on its edge gives the body's; a sketch where no
  // body is under the cursor still is picked. The curves and points of
  // `kept` (the sketch that sketch mode edits) keep their place.
  void setSketchesBehind(bool on, const QString& kept = QString()) {
    m_sketchesBehind = on;
    m_sketchKept = on ? kept : QString();
  }
  // While an input takes sketch profiles (Extrude, Revolve, ..., new or
  // edited; mitcad#1222): the regions shown are drawn over the bodies, in
  // a layer of their own without a depth test, with their selection
  // highlights and their hover, and a region under the cursor is picked
  // before the bodies' faces, the bodies and the planes in front of it
  // (PickContext.hpp's setPickAhead), also where its plane lies inside or
  // behind a body. Where no region is under the cursor, the face is picked
  // as before. Logged as "View profiles first: on" / "off".
  void setProfilesFirst(bool on);
  // While an input takes sketch profiles and sketch curves both
  // (InputDef::curvesBehindProfiles, mitcad#3447: Revolve's, Sweep's and
  // Loft's Profiles): a sketch curve under the cursor gives way to a
  // sketch region there (PickContext.hpp's setPickYield), so that a path
  // or rail drawn across a profile, or a small circle's own curve, does not
  // take the click meant for the region; a curve where no region is under
  // the cursor is picked as before. A sketch point, of any sketch, gives
  // way to the regions under the cursor the same way (mitcad#4179: Sweep's
  // and Loft's Profiles also take points, and a circle's center or the
  // points of a path drawn across a small profile took every click meant
  // for its region); a sketch point where no region is under the cursor,
  // such as a tip at the path's end, and the vertices, construction points
  // and the origin keep their place.
  void setCurvesBehindProfiles(bool on) { m_curvesBehindProfiles = on; }
  // While an input takes a sketch text's outline as the whole text
  // (InputDef::textOutlinesBehindLetters, mitcad#4339: Extrude's and
  // Emboss's Profiles): a text's outline under the cursor gives way to a
  // letter or counter there (isTextRegion), so that a click inside a
  // letter, also in a stroke thinner than the outline's pick width, picks
  // that letter; the outline is picked from outside the letters, also over
  // a region around the text.
  void setTextOutlinesBehindLetters(bool on) { m_textOutlinesBehindLetters = on; }
  // While an input that takes sketch profiles names a sketch whose regions
  // go first (InputDef::profilesFirstOf, mitcad#5378: Extrude's Profiles
  // and its Sketch): under the cursor, that sketch's regions come before
  // another sketch's region found first (PickContext.hpp's
  // setPickSketchFirst), so that where sketches made of the same curves
  // lie on top of each other a click and the hover take the Sketch's
  // region. Elsewhere, and with no sketch (empty), the order stays.
  // Logged as "View profiles of <sketch> first" / "View profiles of no
  // sketch first" when it changes.
  void setProfilesOfFirst(const QString& sketch);
  // Which of the profiles shown lie in planes of their own, not in their
  // sketch's (a 3D sketch's loops, mitcad#7383): setProfilesOfFirst puts
  // none of them first and none behind, since one that covers another
  // sketch's region lies in front of it, not on it. Set before
  // setProfiles.
  void setProfilesInOwnPlanes(std::set<ProfileKey> profiles) { m_profilesInOwnPlanes = std::move(profiles); }

  // The rendered view (docs/rendering.md): the image fills the view
  // (stretched; a frame that refines is smaller) over the bodies, which
  // keep their depth and stay pickable; their edges and the layout grid
  // are not drawn; the orientation cube, sketches, datums, highlights and
  // previews are drawn over it, hidden by the bodies as in the shaded view.
  // A null image draws the bodies again. While the rendered mode is on
  // (setRenderedMode), the bodies are in a layer of their own under the
  // image's. The image is of the camera and size of the view when it is
  // set: once either changes, the view draws the bodies again before its
  // next frame (no image of an old camera over a moved view, mitcad#214).
  void setRenderedImage(const QImage& image, const QString& timingDetail = QString());
#ifdef __APPLE__
  void setRenderedSurface(std::shared_ptr<render::MacFrameLease> frame, const render::FrameInfo& info,
                          const QColor& top, const QColor& bottom, const render::Look& look);
#endif
  void setRenderedMode(bool on);
  bool showsRenderedImage() const {
#ifdef __APPLE__
    if (m_renderedSurface) return true;
#endif
    return !m_renderedImage.isNull();
  }
  // How long the last frame of the whole scene took to draw, in ms: what
  // showing another rendered image costs (render/FramePace.hpp, mitcad#7903).
  qint64 sceneFrameMs() const { return m_sceneFrameMs; }
  // The camera the view draws with, for the renderer to follow.
  const occ::handle<Graphic3d_Camera>& viewCamera() const { return m_view->Camera(); }
  // Whether the user is navigating the view (a button held, a wheel burst
  // or gesture that has not kept still for a moment, a camera animation;
  // ViewNavigation), as of the last frame drawn; navigationFinished() when
  // it ends (mitcad#214).
  bool isNavigating() const override { return m_navigationState.active(); }
  // How many drawn frames had another camera than the frame before them
  // (its eye, center, up, scale or projection): what is placed by the
  // camera is placed again only when this changed (mitcad#2997).
  quint64 cameraChanges() const override { return m_cameraChanges; }
  // The background's colours, top and bottom (the same for one colour).
  void backgroundColors(QColor& top, QColor& bottom) const;
  // Whether the background is dark (what is drawn over it needs light lines).
  bool backgroundDark() const override { return m_backgroundDark; }
  // The tone of the sketch halos (mitcad#302) as an sRGB colour: dark on a
  // dark background, light on a light one. The geometry's halos and the
  // dimensions' (painted by `SketchOverlay`, mitcad#633) take it from here
  // so that they cannot drift apart.
  QColor sketchHaloColor() const override;
  // A command that starts shows the profiles given next, and nearly always
  // takes them: a dense sketch's have their copies through the bodies and
  // their outlines on the curves, which they lose then, made only before the
  // next frame (settleProfiles, mitcad#6402).
  void setProfilesAwaited(bool awaited) { m_profilesAwaited = awaited; }
  // Replaces the visible sketch profiles (planar faces, placed already);
  // `occurrences` are those that place the sketches of components. Those
  // in `unfilled` (regions outside their sketch's outline set, a hole's
  // disc, mitcad#2194) are drawn without fill: their outline only, hovered
  // and picked as the others; logs "Profiles without fill: <n> [<sketch>
  // <region>, ...]" ("none") when that set changes.
  void setProfiles(const std::vector<std::pair<ProfileKey, TopoDS_Shape>>& profiles,
                   const std::map<std::string, QString>& occurrences = {},
                   const std::set<ProfileKey>& unfilled = {});
  // Remove only this sketch's filled regions while its geometry is dragged.
  void removeSketchProfiles(const QString& sketch);
  std::size_t profileCount() const { return m_profiles.size(); }
  // The shown profiles drawn without fill (mitcad#2194, setProfiles).
  std::size_t unfilledProfileCount() const { return m_unfilledProfiles.size(); }
  void setSketchEntities(const std::vector<SketchEntityDisplay>& entities);
  // Lets go of a dense sketch set aside while hidden (mitcad#6402): another
  // design is opened.
  void forgetSketchesAside();
  // Frees the lists a change of setSketchEntities no longer shows, in slices
  // between events (mitcad#6402); those of the change before go at once.
  void releaseLater(std::vector<SketchEntityDisplay>&& gone, std::vector<SketchEntityDisplay>&& others);
  // The Sketch Palette's Show points off (mitcad#1705, mitcad#1764; off by
  // default, Preferences › Sketch › Show sketch points, mitcad#3625): the
  // points on curves of every shown sketch, the edited one, finished ones
  // and 3D sketches, are drawn without their markers, while they stay
  // pickable, so that the hover, snaps, drags and selection work as before
  // (the sketch overlays paint the edited sketch's hovered point,
  // setHighlights the selected ones). A curve's centre keeps its marker and
  // a lone point is drawn as a small cross (mitcad#3669). False: every
  // point drawn.
  void setSketchPointsHidden(bool hidden) override;
  bool sketchPointsHidden() const override { return m_sketchPointsHidden; }
  // Preferences › Sketch › Show center points (mitcad#4705, on by default):
  // false, while the points are hidden a curve's centre is drawn without
  // its marker as the other points on curves (still pickable); lone
  // points keep their crosses, and with the points shown every centre is
  // drawn whatever this says.
  void setSketchCentresShown(bool shown) override;
  bool sketchCentresShown() const override { return m_sketchCentresShown; }
  // A command's input takes sketch points outside sketch mode (mitcad#5963:
  // Hole's Place On and Sketch Points, the other place inputs): while true,
  // every shown sketch's points are drawn as Show points on draws them,
  // with their markers (end points of lines and arcs, centres and lone
  // points), whatever setSketchPointsHidden and setSketchCentresShown say,
  // so that the user sees where to click; the hover and the picks are as
  // before. False again: drawn as those settings say. Logs "Sketch points
  // shown for the input: on|off" when it changes (UI tests).
  void setSketchPointsTaken(bool taken);
  bool sketchPointsTaken() const { return m_sketchPointsTaken; }
  // The sketch that sketch mode edits (mitcad#1762; empty: none). Its
  // curves and points are drawn a second time through the bodies: in a
  // layer of their own after the points' layer, without a depth test and
  // writing no depth, about a third as strong in their own colours, the
  // curves dashed (a centre line keeps its dash-dot), the points' markers
  // faint. In sight, the entity itself is drawn under its copy in the same
  // colour, which leaves it as it was; behind a face only the faint copy
  // shows. The copies are not pickable: picks and the hover stay as they
  // were. Other sketches shown are drawn as before (outside sketch mode,
  // setSketchesThroughBodies draws them all through). Logs "Sketch through
  // the bodies: <sketch> <n> curve(s), <m> point(s), dimmed, curves
  // dashed" ("none") when it changes. Its curves and points also come
  // before the other items of the model in picks (editedSketchPickItem,
  // mitcad#2729; logs "Pick priority: sketch curve <sketch>/<id> before a
  // nearer item" when a click took one before a nearer item).
  void setSketchThrough(const QString& sketch) override;
  // Every shown sketch through the bodies outside sketch mode (mitcad#1931,
  // View › Sketches Through Bodies, a preference, on by default): while no
  // sketch is edited (setSketchThrough empty), each shown sketch's curves
  // and points get the edited sketch's faint copies, and each shown
  // profile a faint copy of its fill (half its own opacity, blended in
  // place as the curves' copies are, its boundary left to the curves),
  // in the same layer; a profile has none while an input takes profiles
  // (setProfilesFirst draws the regions through the bodies itself). In
  // sketch mode only the edited sketch is drawn through, as before. Off:
  // no copies outside sketch mode. Not pickable; logs "Sketches through
  // the bodies: <sketch> <n> curve(s), <m> point(s), <k> profile(s)
  // [<regions>]; ... dimmed, curves dashed, profiles faint" ("none",
  // "off", "the edited sketch only") when it changes.
  void setSketchesThroughBodies(bool on);
  bool sketchesThroughBodies() const { return m_sketchesThroughBodies; }
  // The selection through the bodies (mitcad#1956, GitHub #395, View ›
  // Selection Through Bodies, a preference, on by default): every selected
  // face, edge, profile, sketch curve and point gets a faint dashed copy in
  // the selection's colour (a point a faint ball), and a selected body or
  // component a faint copy of its faces (no lines, so its own hidden back
  // edges get none), in a layer after the sketches' copies without a depth
  // test, not pickable. Where nothing hides the item the copy lies on its
  // own highlight; behind a body only the copy shows, so what is in front
  // still reads as in front. The copies are drawn from the highlight's own
  // lines and the triangles the body's job made: nothing is meshed for
  // them (a body with a face left unmeshed gets no copy). None for a light tint, a feature's input lines and a
  // hover look (each has its own), an item inspected through what hides it
  // (its dashed copy, drawHidden) or a region while an input takes
  // profiles (drawn through the bodies already). They follow the section
  // analysis' or Hide Above Sketch's plane (setSectionCaps): what it cuts
  // away has no copy. Logs "Selection through the bodies: <kind>
  // <owner>/<name>, ... (the first eight, then "<k> more"); <n> copies,
  // nothing meshed" ("none", "off") when it changes.
  void setSelectionThroughBodies(bool on);
  bool selectionThroughBodies() const { return m_selectionThroughBodies; }
  void setDatums(const std::vector<DatumDisplay>& datums);
  // The shapes the shown sketch profiles, sketch entities and datums are
  // drawn from, for UI tests (mitcad#1586): the view's own, built on the
  // UI thread from the model's numbers, which their presentations mesh
  // there; none is a shape of the model's (expect-view-own-shapes).
  struct OwnShapes {
    std::vector<TopoDS_Shape> profiles;
    std::vector<TopoDS_Shape> sketchEntities;
    std::vector<TopoDS_Shape> datums;
  };
  OwnShapes ownShapes() const;
  // The design's origin as the view draws it, for UI tests (mitcad#1642,
  // expect-view-origin and the log line "View origin drawn: ..."): the
  // origin planes, axes and point displayed with something in their
  // presentations, a plane's square with its face meshed.
  struct OriginDrawing {
    QStringList planes;
    QStringList axes;
    QStringList points;
    bool empty() const { return planes.isEmpty() && axes.isEmpty() && points.isEmpty(); }
  };
  OriginDrawing originDrawing() const;
  // How a shown body's lines are drawn, for UI tests (mitcad#1633,
  // expect-view-edges): from detached copies of its edges (ViewEdges), how
  // many, the fewest segments a quarter turn its circles and arcs are cut
  // in and the largest distance of a segment's middle from its circle; and
  // of the edges of the highlights shown that are the body's, how many
  // are drawn with the body's own copies (on the same polylines).
  struct EdgeDrawing {
    bool shown = false;
    int edges = 0;
    int circles = 0;
    double fewestPerQuarter = 0.0;
    double largestSag = 0.0;
    int highlightEdges = 0;
    int highlightShared = 0;
    // The body's edges drawn, and its smooth seams left out (mitcad#1773).
    int drawnEdges = 0;
    int seams = 0;
  };
  EdgeDrawing edgeDrawing(const std::string& uid) const;
  // The highlights of sketch curves against the curves they highlight, for
  // UI tests (mitcad#1633, expect-sketch-highlights-on-curves): how many
  // were matched with their shown curve, and the farthest a highlight's
  // polyline point lies from the curve's polyline, in millimetres and in
  // the view's pixels now.
  struct SketchHighlightFit {
    int curves = 0;
    double millimetres = 0.0;
    double pixels = 0.0;
  };
  SketchHighlightFit sketchHighlightFit() const;
  // For UI tests (expect-sketch-point-markers, mitcad#1764): how many of
  // this sketch's shown points are drawn with their markers and how many
  // without (Show points off, setSketchPointsHidden); of those Show points
  // off leaves in sight (mitcad#3669), the centres with their markers and
  // the lone points as crosses apart.
  struct SketchPointMarkers {
    int drawn = 0;
    int hidden = 0;
    int centres = 0;
    int crossed = 0;
  };
  SketchPointMarkers sketchPointMarkers(const QString& sketch) const;
  // "<n> drawn, <m> hidden (centres <c>, crosses <k>)", as logged.
  static QString sketchPointMarkerCounts(const SketchPointMarkers& markers);
  // Draws the selection (replacing what it drew before). A large one is
  // drawn in slices over later turns of the event loop (mitcad#1631), so
  // that Esc, a click or another selection is handled meanwhile; the next
  // call drops what is left. A whole body is drawn as shadows of the view's
  // own presentations of it, a body's selected faces or edges as one object.
  // Picked regions drawn already stay as they are (view/RegionHighlights.hpp).
  // A timeline feature of thousands of faces waits for the double-click's
  // time (mitcad#6402): what was drawn stays until then.
  void setHighlights(const std::vector<HighlightDisplay>& highlights);
  // Whether setHighlights still has highlights to draw.
  bool highlightsPending() const;
  // Lets go of those that wait for a double-click's time: the double-click
  // came, and its command shows highlights of its own.
  void dropWaitingHighlights();
  // Semi-transparent preview of the active command; null clears it, and
  // either clears the guide beside it (setPreviewGuide).
  void setPreview(const TopoDS_Shape& shape, PreviewStyle style = PreviewStyle::Add);
  // What a command takes away whole (mitcad#8152: Delete's picks and what goes
  // along), each item with its shape, in place of setPreview's: opaque in
  // PreviewRemove, shaded, with its edges and outline at the highlight's
  // width in that red made readable against the body's own color
  // (takenAwayOutline); a shape of lines alone (a mount's joint) in the
  // outline's color, over the component it mounts. Hidden by the bodies in
  // front of it, under the highlights and the hover, never picked. setPreview
  // and the like clear it. Logged for the UI tests when it changes: "View
  // takes away: fill #rrggbb; <n> over <own #rrggbb> outlined #rrggbb,
  // <ratio>:1, <w> px[ lines]; ..." ("none").
  void setTakenAway(const std::vector<std::pair<SelectionItem, TopoDS_Shape>>& things);
  // The preview of a component being placed (mitcad#6717): its bodies in
  // their own appearances (their textures found already,
  // resolvePlacedTextures), as they show once placed, instead of the
  // preview's blue; the wireframe styles, which draw no faces' colours, draw
  // it blue. Never picked; it takes the place of setPreview's and goes with
  // the next one. Where it lies exactly over a body of the design, the
  // body is seen. For the UI tests: "View placing look: <appearance id, or
  // default> #rrggbb[ textured][, <n> faces <id> #rrggbb]; ...", an entry
  // per body, "preview color" where drawn blue and "none" when it goes,
  // when it changes.
  void setPlacedPreview(const std::vector<PlacedBody>& bodies);
  // A second preview beside setPreview's (mitcad#1979): Measure's pick axes
  // and axis distance, dashed and thinner in the dimension colour, in the
  // top layer (hidden by the bodies in front of it, as a preview is) and so
  // under a MeasurementWire's main distance and its end marks, which stay
  // whole where the two lie on one line. Never picked; null clears it.
  // Logged for the UI tests: "Preview measurement guide: <line type>,
  // displayed wireframe <0|1>, top layer <0|1>; lines: from x,y,z to x,y,z;
  // …" (straight edges, each with its ends; other edges counted). Like a
  // MeasurementWire preview, drawn from its usable parts only
  // (view/MeasurementWire.hpp, mitcad#2989): an edge without a curve is
  // left out, never thrown.
  void setPreviewGuide(const TopoDS_Shape& shape);
  // The whole tool of a cut beside setPreview's Remove (mitcad#6251): a
  // neutral dashed outline seen through the bodies, so that how far the
  // tool reaches shows without looking like material removed. Never
  // picked; setPreview and null clear it. Logged for the UI tests when it
  // changes: "View cut reach: dashed, opacity 0.7, topmost 1" ("none").
  void setPreviewReach(const TopoDS_Shape& shape);
  // Edges beside setPreview's, each shape's in a colour role of its own
  // (Continuity Analysis' classes, mitcad#2521): solid and 3 px wide, in
  // the top layer (hidden by the bodies in front of them, drawn over the
  // bodies' own edges), in the role's colour for the view's background when
  // set. Never picked; setPreview and an empty list clear them. Logged for
  // the UI tests: "Preview colored edges: <role> <count>, …", the count a
  // compound's items (one per analysed edge), else the shape's edges
  // (none: "Preview colored edges: none").
  void setPreviewEdges(const std::vector<std::pair<TopoDS_Shape, ColorRole>>& edges);
  // A part of an Interference preview drawn stronger (mitcad#5423: the
  // overlap of the result row the pointer is over or that is chosen):
  // opaque in the Interference role with a wider boundary, in the topmost
  // layer in front of the rest of the preview, never picked; the rest of
  // the preview fainter meanwhile. Null (and setPreview) clears it, the
  // preview's strength back. Logged "View interference emphasis: on, others
  // at transparency <t>" or "… emphasis: none".
  // Of a measurement wire (mitcad#7237: a Tolerance Stack's arrow): its
  // edges wider in the Hover role, in front of the rest, which stays as it
  // is; logged "View wire emphasis: on" or "… none". Nothing for another
  // preview style.
  void setPreviewEmphasis(const TopoDS_Shape& shape);
  // A provisional drag presentation (mitcad#636, framework/DragProxy.hpp):
  // the mesh at each placement, see-through amber with dashed edges and
  // not pickable, standing in for the command preview's tool, which is
  // hidden meanwhile (setPreview keeps it for when this is cleared). Null
  // clears it. Drawn from the mesh only: nothing is read from the model.
  void setProvisional(const std::shared_ptr<const ProxyMesh>& mesh, const std::vector<gp_Trsf>& placements);
  bool provisionalShown() const { return !m_provisional.IsNull(); }
  // Frames drawn so far (paintGL), for the drag timings' logs (mitcad#636):
  // what was submitted, not what the screen showed.
  void setDocumentVisible(bool visible);
  bool documentVisible() const { return m_documentVisible; }
  quint64 framesDrawn() const { return m_framesDrawn; }
  // Logs "<what>: first frame <ms> ms after it began" once the next frame
  // is drawn, the time taken from `started` (an open, mitcad#878): what an
  // open costs until the design shows. A later call replaces a pending one.
  void logFirstFrame(const QString& what, const QElapsedTimer& started);
  // Outline of the sketch shape being drawn; null clears it.
  void setSketchPreview(const TopoDS_Shape& shape);

  // What can be picked: kinds, and optionally a finer test.
  void setPickFilter(SelectFilter filter, std::function<bool(const SelectionItem&)> test = {}) override;
  // A model job owns the document and its geometry. Keep drawing cached
  // presentations, but do not resolve owners or call command predicates.
  // `sceneStays`: the job changes nothing shown (the selection card's reads,
  // mitcad#6488; any job that only reads, mitcad#6489), so a frame is drawn
  // only where the hover changes.
  void setPickingSuspended(bool suspended, bool sceneStays = false);
  bool pickingSuspended() const { return m_pickingSuspended; }
  // A click on the view that picked nothing because a job held picking
  // (mitcad#3827: an edge clicked while Fillet's preview was computed) is
  // kept and taken where it was once the job has ended, as a click there
  // then: picked() follows with what it picks, unless the view moved
  // meanwhile. Only while a command's pick input asks for it
  // (setKeepsBusyClicks: not a click on a command's plane, which it takes
  // at once, nor with no command); off, or a command that ends, drops the
  // ones kept (suspendedClicksDropped). Several are taken in their order,
  // one per turn of the event loop; a second click with the same keys where
  // one is kept already is that one (mitcad#7012). `onlyLast`: the newest
  // click replaces the one kept (the selection outside commands, which a
  // click replaces).
  void setKeepsBusyClicks(bool keeps, bool onlyLast = false);
  void dropSuspendedClicks();
  bool keepsClicks() const { return !m_suspendedClicks.empty(); }
  // The number of the last click reported (clickedAt, picked); 0 before any.
  quint64 lastClick() const { return m_clickSerial; }
  // A click or a window released whose frame has not come yet is picked
  // now, as that frame would have (mitcad#7012: OK comes after the clicks
  // made before it). `before` says what comes next, for the log.
  void applyPendingPicks(const QString& before);
  // A selection scope (mitcad#217, framework/SelectionScope.hpp): `kinds`
  // can be picked, `expanded` (which holds them) while Shift is held over a
  // click; `test` decides each item by how it is picked: a click or a
  // window, Shift, and for body edges which part of the edge was hit (in
  // sight or behind the faces of the shown bodies, seen from the camera
  // now). Shift pressed or released picks again under the pointer, so the
  // hover shows what the click would select.
  using PickTest = std::function<bool(const SelectionItem&, const PickCase&)>;
  void setPickScope(SelectFilter kinds, SelectFilter expanded, PickTest test);
  // The faces that hide what lies behind them although the pick refuses
  // them (InputDef::refusedFaceHides, mitcad#7314): a click or the hover
  // there takes no face behind one, and the click is the refusal's
  // (takeRefusedClick). After setPickFilter or setPickScope, which end it.
  void setRefusedFacesHide(std::function<bool(const SelectionItem&)> hides) { m_refusedFaceHides = std::move(hides); }
  // The bodies and sketches whose Selectable is off (mitcad#3244, GitHub
  // mitcad/Mitcad#830; DocumentSnapshot::unselectable: owner a body's or a
  // sketch's uid, each in one occurrence, "" the root's): they stay drawn
  // as they are, but nothing of them is picked, whatever the filter, the
  // scope (Shift too) or a command's input takes: not their faces, edges,
  // vertices or the body (an owner a body's uid), nor their profiles,
  // curves and points (a sketch's uid). The hover, clicks, window
  // selections, the pick list and shownItems() all skip them, so a click
  // at an overlap takes what else is under it. The sketch being edited
  // (setSketchThrough) stays pickable. Logs "Unselectable in the view:
  // <owner> in <occurrence>, ..." ("none") when it changes.
  void setUnselectable(const Selection& items);
  bool unselectable(const SelectionItem& item) const;
  bool shiftHeld() const { return m_shiftHeld; }
  // The keys held with the mouse's last move, press or release over the
  // view (mitcad#1713: Flex's Shift for a live route, Alt for a node free
  // in space).
  Qt::KeyboardModifiers pointerModifiers() const { return m_pointerModifiers; }
  // The last window selection in widget pixels, and whether it also took
  // what it crosses (dragged to the left).
  QRectF lastWindow() const { return m_windowRect; }
  bool lastWindowCrossing() const { return m_windowCrossing; }
  // With MITCAD_LOG_TIMING (mitcad#670): the main window has applied the
  // last window selection; logs the time since its release ("window
  // selection applied") and, at the end of the next frame, until it shows
  // ("window selection shown").
  void windowSelectionApplied();
  // Whether the window selection being reported now keeps only one kind of
  // what it holds, the first of preferredKindOrder() it takes (asked as the
  // window's pick is applied; mitcad#5721: the main window's selection
  // outside commands and sketches). Then the view names the window's
  // owners kind by kind in that order and stops at the first kind the
  // filter takes, instead of naming and testing every face, edge and vertex
  // of a dense assembly only to drop them; `picked` reports that kind only.
  // Unset, or false, every kind the filter takes is reported, as before.
  void setWindowKeepsOneKind(std::function<bool()> keeps) { m_windowKeepsOneKind = std::move(keeps); }
  // Esc that clears the selection (mitcad#5721): a window released but not
  // picked yet (OCCT picks it on the next frame) picks nothing; its
  // rectangle goes. Returns whether there was one.
  bool dropPendingWindow();
  // For UI tests (MITCAD_LOG_EDGE_PLACES): per edge of the shown bodies, a place
  // in the widget where a click hits that edge first among what the view
  // offers now, one where the edge is in sight and one where it is behind
  // faces (when it has such parts in the view).
  struct EdgePlace {
    SelectionItem item;
    QPoint at;
    EdgeSight sight = EdgeSight::Visible;
  };
  std::vector<EdgePlace> edgePlaces();
  // Whether a point of the design is in sight, not behind a face of a shown
  // body seen from the camera now: the test a click on a body edge makes
  // (mitcad#217). Sketch Dimension takes body geometry out of the sketch
  // plane only where it is in sight (mitcad#866).
  bool inSight(const gp_Pnt& point) const override { return !occluded(point); }
  // Dragging components (mitcad#55).
  void setOccurrenceDrag(OccurrenceDrag drag) { m_occurrenceDrag = std::move(drag); }
  // Esc during a component's drag (mitcad#5166): the owner's `finished` is
  // told it is cancelled, and the rest of the press (its moves, its
  // release) does nothing. False when no drag moves a component.
  bool cancelOccurrenceDrag();
  // A command's drag on a plane of its own (mitcad#3997), while `owner`
  // set it: clearPlaneDrag leaves another owner's, and drops a drag held
  // without telling the owner (it is going).
  void setPlaneDrag(const QObject* owner, PlaneDrag drag);
  void clearPlaneDrag(const QObject* owner);
  // A command's drag on its plane is held (pressed, not let go).
  bool planeDragHeld() const { return m_planeDragHeld; }
  // The move cursor while a component is dragged (mitcad#150), not over one
  // that a drag would move (mitcad#7378): there the pointer picks. The end
  // of the drag, however it ends, puts the picking pointer back.
  void setDragCursor(bool shown);
  // A hand over a part taken in hand (the gravity tool, mitcad#1713): open
  // over it, closed while it is held; before the move cursor.
  enum class HandCursor { None, Open, Closed };
  void setHandCursor(HandCursor hand);
  HandCursor handCursor() const { return m_handCursor; }
  // Preferences › Display › High-contrast pointer (mitcad#3368,
  // view/PointerPreference.hpp; off by default): the idle arrow becomes the
  // high-contrast arrow and a sketch tool's precision cross its
  // high-contrast form, same hot spots (framework/Cursors.hpp), and the
  // idle sketch pen gets its opaque halo (mitcad#3609); the hand and the
  // move cursor stay the system's. Changed: the cursor at once, logged
  // ("3D view cursor: ..." or, in a sketch, "Sketch cursor: ..., high
  // contrast").
  void setHighContrastPointer(bool on);
  bool highContrastPointer() const { return m_highContrastPointer; }
  // Preferences › Display › Sketch pen pointer (mitcad#3911,
  // view/PointerPreference.hpp; on by default): off, a sketch being edited
  // shows the idle arrow (of the chosen contrast) instead of the sketch
  // pen. Changed while a sketch is edited: the cursor at once, logged
  // ("Sketch cursor: pen, ..." or "Sketch cursor: arrow" or the
  // high-contrast arrow's line).
  void setSketchPenPointer(bool on);
  bool sketchPenPointer() const { return m_sketchPenPointer; }
  // Preferences › Display › Sketch precision cross (mitcad#4442,
  // view/PointerPreference.hpp; off by default): on, a running sketch tool
  // (setSketchInput) shows the precision cross; off, the idle arrow (of
  // the chosen contrast), and the sketch overlays draw the tool's badges
  // beside it (sketchBadgesAtArrow, paintPointerBadges). Changed while a
  // tool runs: the cursor at once, logged ("Sketch cursor: bitmap ..." or
  // "Sketch cursor: arrow, icon <name>...").
  void setSketchPrecisionCross(bool on);
  bool sketchPrecisionCross() const { return m_sketchPrecisionCross; }
  // A sketch tool runs with the cross off (mitcad#4442): its badges go
  // beside the arrow, drawn by the sketch overlay; the tool's icon and
  // whether its next pick makes construction geometry.
  bool sketchBadgesAtArrow() const override { return m_sketchInput && !m_sketchPrecisionCross; }
  const QString& sketchToolIcon() const override { return m_sketchToolIcon; }
  bool sketchConstructionBadge() const override { return m_sketchInput && m_sketchConstruction; }
  // Preferences › Display › Hidden edge style (mitcad#3313,
  // view/HiddenEdgeStylePreference.hpp; Normal Dashes by default): how
  // Shaded with Hidden Edges and Wireframe with Hidden Edges draw the edges
  // behind faces. Changed: the kept dash period is dropped and every
  // body's hidden edges are laid again at once (updateHiddenEdgeDashes) in
  // the style's colour (hiddenEdgeColor); logged ("View hidden edge style:
  // <id>").
  void setHiddenEdgeStyle(HiddenEdgeStyle style);
  HiddenEdgeStyle hiddenEdgeStyle() const { return m_hiddenEdgeStyle; }
  // Preferences › Graphics › Anti-aliasing (mitcad#5002, GitHub
  // mitcad/Mitcad#1649, view/ViewportAntialiasingPreference.hpp; Auto by
  // default): the view's multisampling. Before the first attach kept for
  // it; after it the view draws with the new samples at once (as after a
  // live resize, mitcad#2967) and the log says the choice ("Viewport MSAA
  // 2 samples (Preferences)"). MITCAD_VIEWPORT_AA decides over it when set.
  void setViewportAntialiasing(ViewportAntialiasing choice);
  ViewportAntialiasing viewportAntialiasing() const { return m_antialiasing; }
  // The driver's GL_MAX_SAMPLES, read at the first attach; 0 until then.
  int maxSamples() const { return m_maxSamples; }
  // Whether the view draws without samples whatever Anti-aliasing says
  // (Windows with Intel's driver, mitcad#7299, viewportSamplesWithheld);
  // false until the first attach. MITCAD_VIEWPORT_AA still decides over it.
  bool samplesWithheld() const;
  // Preferences › Display › Body edge color and Body edge width
  // (mitcad#3839, view/BodyEdgeLook.hpp; the Edge role and Thin by
  // default): the colour and width of the bodies' plain edges in every
  // display style that draws them (face boundaries, faces with colours of
  // their own, the edges in sight, the wireframe styles' edges and
  // outlines, a transparent body's edges). The edges behind faces, the
  // selection and the hover keep their looks; a body under an edited
  // sketch (BodyDisplay::sketchBackdrop) keeps the default look. With
  // Ignore body appearances in wireframe styles (mitcad#5819) the wireframe
  // styles draw every body's edges in the colour, not in its appearance's
  // darker one, unless View › Component Colors is on (wireEdgeColor).
  // Changed: every body drawn again at once; logged ("View body edges:
  // ...").
  void setBodyEdgeLook(const BodyEdgeLook& look);
  const BodyEdgeLook& bodyEdgeLook() const { return m_bodyEdgeLook; }
  // The point under a widget position on the plane through `through` that
  // faces the viewer; none when the view looks along it.
  std::optional<gp_Pnt> viewPlanePoint(const QPointF& position, const gp_Pnt& through) const;
  // The point of a plane (in the design) under a widget position, where the
  // pointer's ray meets it (mitcad#1196: BUILD's first part on a chosen
  // plane); none when the view looks along the plane or it lies behind
  // the eye there.
  std::optional<gp_Pnt> planePoint(const QPointF& position, const gp_Ax3& plane) const;
  // The pointer's ray under a widget position, in the design: a point on it
  // and its unit direction into the view (mitcad#1525: a 3D sketch's tools
  // place points on planes and axes in space); none before the view has a
  // window.
  std::optional<std::pair<gp_Pnt, gp_Dir>> pointerRay(const QPointF& position) const override;
  SelectFilter pickFilter() const { return m_filter; }
  // Colour of the highlight under the mouse: see-through and unlit, with
  // the face's boundary, edges and vertices opaque, hidden by nearer
  // geometry (mitcad#149; as the selections of setHighlights()).
  void setHoverColor(const QColor& color);
  // A command's active selection input's colour as the hover's (mitcad#3180):
  // as setHoverColor, but over a construction plane, axis, point or curve
  // and a sketch curve the colour is readableHoverColor's against the
  // object's own (the view's Hover where the input's is under 3:1 against
  // it, as the input's orange over the datums' orange). setHoverColor ends
  // it. Logs "Command hover: <item> in <role>, <ratio>:1" for the object
  // under the mouse when that changes while it lasts (UI tests, with
  // MITCAD_LOG_PICKS).
  void setInputHoverColor(const QColor& color);
  // Preferences › Display's Selection color and Selected line width
  // (mitcad#1803): OCCT's own selection drawn in the colour, the hover's and
  // the highlights' lines (edges, curves, wires, face boundaries) at the
  // width times the device pixel ratio; the highlights shown are drawn
  // again. The highlights' colours are the caller's (HighlightDisplay).
  // Logs "View selection look: color #1f7aff, line width normal; edges 4 px
  // (4 x ratio 1), face boundaries 3 px, plain edges 1 px" when it changed,
  // and, after each drawing of highlights with an edge's or a curve's,
  // "View highlight line: edge 4 px (4 x ratio 1), color #1f7aff; plain
  // edges 1 px" from what OCCT draws it with.
  void setSelectionLook(const SelectionLook& look);
  const SelectionLook& selectionLook() const { return m_selectionLook; }
  // Preferences › Sketch's custom style for fully constrained curves
  // (mitcad#3201): with it on, a fully constrained curve (a centre line
  // too, keeping its dash-dot; not construction or projected geometry,
  // not a point) is drawn in its colour and line width times the device
  // pixel ratio, without the outline (hasSketchHalo), and its copy through
  // the bodies in the same colour and width, dashed and faint as before;
  // off, as the view chooses. The curves shown are restyled at once. Logs
  // "Sketch constrained curves: ..." (logConstrainedCurves) when it changed.
  void setConstrainedCurveLook(const ConstrainedCurveLook& look);
  const ConstrainedCurveLook& constrainedCurveLook() const override { return m_constrainedLook; }
  // Preferences › Sketch › Profile fill (mitcad#4496, GitHub
  // mitcad/Mitcad#1507): every shown region, the finished sketches' and the
  // edited sketch's, filled in its colour at its opacity (styleProfile), a
  // region outside the active component paler in proportion, the copies
  // through the bodies at half the region's opacity, and the hover over a
  // region with a fill no more opaque than the regions', its outline in the
  // hover's colour (styleProfileHovers). The regions shown are restyled at
  // once. Logs "View profile fill: ..." (logProfileFill) when it changed.
  void setProfileFillLook(const ProfileFillLook& look);
  const ProfileFillLook& profileFillLook() const { return m_profileFillLook; }
  // Preferences › Sketch › Projected line width (mitcad#4536, GitHub
  // mitcad/Mitcad#1491): every shown projected curve, the edited sketch's
  // and the finished sketches', 2D and 3D, drawn at its width times the
  // device pixel ratio, its copy through the bodies too, in its colour as
  // before; a highlight or hover over one never narrower than the curve.
  // The curves shown are restyled at once (their picks, hover and selection
  // stay). Logs "Sketch projected curves: ..." (logProjectedCurves) when it
  // changed.
  void setProjectedLineWidth(ProjectedLineWidth width);
  ProjectedLineWidth projectedLineWidth() const override { return m_projectedWidth; }
  // Preferences › Display › Plane color (mitcad#4680, GitHub
  // mitcad/Mitcad#1616; view/PlaneAndConstructionColors.hpp): every shown
  // origin and construction plane (a component's and Create Sketch's over
  // the bodies too) filled in `color` with its outline drawn from it
  // (planeOutlineColor); nothing: the DatumPlane fill and the DatumAxis
  // outline as before. Transparency, the inactive component's paleness,
  // picks, hover and the plane pick cue stay as they are; axes and points
  // keep DatumAxis. Restyled at once; logs "View plane color: ..."
  // (logPlaneColor) when it changed.
  void setPlaneColor(const std::optional<QColor>& color);
  // Preferences › Sketch › Construction curve color (mitcad#4680): every
  // shown free construction curve, 2D and 3D, edited or finished, with its
  // copy through the bodies, drawn in `color` with its dashes; nothing: the
  // SketchConstruction orange as before. Fully constrained construction
  // curves and projected curves keep their colours. Restyled at once, the
  // sketch cursor's construction badge with them; logs "Sketch constrained
  // curves: ...; free construction ... in <#rrggbb>, dashed"
  // (logConstrainedCurves) when it changed.
  void setConstructionCurveColor(const std::optional<QColor>& color);
  // The highlights' line widths in device pixels: Selected line width's
  // (selectedEdgeWidth, selectedBoundaryWidth) times the ratio.
  double highlightEdgeWidth() const;
  double highlightBoundaryWidth() const;
  // A milling outline pick's edges (HighlightDisplay::outline, AF3b P4):
  // highlightEdgeWidth and kOutlinePickExtraWidth times the ratio.
  double outlinePickWidth() const;
  // The hover's edges: outlinePickWidth while an input takes outlines
  // first (setEdgesFirst), else highlightEdgeWidth.
  double hoverEdgeWidth() const;
  // The device pixel ratio the view's lines are drawn at: the highlights'
  // widths and the sketches' curves, their halos and a feature's input
  // lines (mitcad#2063) are their logical widths times it, so that they are
  // as wide on a 200 % display as on a 100 % one.
  double lineRatio() const;
  // The period in model units the sketch curves' dashes and dash-dots are
  // laid on the curves with (view/SketchDashes.hpp, mitcad#3076); 0 before
  // the first frame. The sketch overlay cuts its highlights of patterned
  // curves with it, so that their dashes lie on the view's.
  double sketchDashPeriod() const override { return m_sketchDashPeriod; }
  // More of the hover (mitcad#290): the rest of the tangent chain of the
  // edge or face under the mouse, drawn as the hover draws that one (edges
  // in a compound) and not pickable; null takes it away. `item`: that edge or
  // face, whose body the chain is on.
  void setHoverChain(const TopoDS_Shape& shape, const SelectionItem& item = SelectionItem());
  // Whether the face, edge or vertex under the mouse is highlighted (on by
  // default). Off while an input takes the points where clicks hit faces
  // (InputDef::clickPoints, mitcad#4114: Measure's Points on Faces): the
  // view still finds what is under the mouse (the hover's item, its point,
  // the picks), but OCCT draws no highlight of it, and the point pick cue
  // (setPointPickCue) marks the point a click takes instead. Logs "View
  // hover highlight: shown" / "hidden" when it changes.
  void setHoverHighlightShown(bool shown);
  // Whether a face's point under the mouse (a pick's `at`, the hover's
  // point, the point pick cue) is where the line of sight through the
  // pointer's pixel meets the face exactly (on for InputDef::clickPoints,
  // mitcad#4114) rather than the point OCCT's pick found: OCCT takes the
  // face's point nearest the eye within the pick's pixel tolerance, on a
  // sloped face up to the tolerance's pixels away from the pointer.
  void setExactFacePicks(bool exact) { m_exactFacePicks = exact; }
  // The bodies a browser row under the pointer stands for (mitcad#1022):
  // the body `body` placed by `occurrence`, or with an empty `body` every
  // body of the occurrence and of the occurrences in it; none when `shown`
  // is false. They are drawn in the hover colour over the scene, those
  // parts other bodies hide too, fainter (an x-ray look, their face
  // boundaries showing where they are). Nothing is meshed or computed: each
  // body's presentation as the view draws it now is shown again through a
  // shadow of it (OCCT's Prs3d_PresentationShadow, which draws the
  // presentation's own triangles and lines) in two layers, the top one
  // against the scene's depth and one of its own without depth. A body
  // drawn anew or placed elsewhere meanwhile is shown so again with the
  // next scene change. The selection, the picks and the camera stay as
  // they are. Returns how many bodies are highlighted.
  int setBrowserHover(const QString& body, const QString& occurrence, bool shown);
  // The same for every body of several occurrences and of those in them:
  // the components the timeline's cell of an operation's mounts stands for
  // (mitcad#7328).
  int setBrowserHover(const QStringList& occurrences);
  // An unpickable datum overlay, over the bodies, independent of visibility.
  // A null shape clears it; returns true when a datum is drawn.
  bool setBrowserDatumHover(const DatumDisplay& datum);

  // While a sketch tool draws, the left button is the tool's (sketch mode
  // handles it), not the view's: no picking or window selection. The
  // pointer is then the precision cursor (framework/Cursors.hpp) with the
  // tool's icon `toolIcon` while Sketch precision cross is on, else the
  // idle arrow with the badges drawn by the sketch overlay beside it
  // (mitcad#4442); a changed device pixel ratio rebuilds it.
  // `construction`: the tool's next pick makes construction geometry
  // (Construction (X), mitcad#3652): the cursor (or the overlay) shows the
  // construction badge.
  void setSketchInput(bool enabled, const QString& toolIcon = QString(), bool construction = false) override;
  // The sketch input is a 2D sketch tool's (mitcad#4771, called after
  // setSketchInput, which turns it off): a Pointer move gesture whose keys
  // leave out the key chosen in Preferences to pause the alignment hints
  // (Pause alignment hints with: Alt or Shift) navigates while the tool
  // runs. With the default Alt or Shift, as with 3D sketch tools and image
  // calibration, no Pointer move gesture starts during sketch input.
  void setSketchHintKeyNavigation(bool on) override { m_sketchHintKeyNavigation = on; }
  // Whether a 2D sketch tool's input is on (setSketchHintKeyNavigation).
  bool sketchHintKeyNavigation() const { return m_sketchInput && m_sketchHintKeyNavigation; }
  // Construction (X) turned on or off while a sketch tool runs (mitcad#3652):
  // the badge shown or taken away at once, logged ("Sketch cursor: ...,
  // construction"); nothing outside a sketch tool.
  void setSketchConstruction(bool construction) override;
  // While a sketch tool's pick snaps to a point: the cursor shows a square.
  void setSketchSnapping(bool snapping) override;
  // While a sketch is created or edited (mitcad#3609; SketchController and
  // Sketch3dController enter and leave): the idle pointer, where it would
  // otherwise be the arrow, is the sketch pen (framework/Cursors.hpp,
  // high-contrast with the preference); a sketch tool's precision cursor,
  // the hand and the move cursor come before it. Changed: the cursor at
  // once, logged ("Sketch cursor: pen, ..." or, leaving, "Sketch cursor:
  // arrow" or the high-contrast arrow's line).
  void setSketchEditing(bool editing) override;
  // The sketch plane: sketchPlanePoint() gives points in its frame.
  void setSketchPlane(const gp_Ax3& plane) override { m_sketchPlane = plane; }
  // The point of the sketch plane under a widget position (logical pixels).
  std::optional<gp_Pnt2d> sketchPlanePoint(const QPointF& position) const override;
  // The rest of the sketch view (mitcad#5845, view/OcctViewerSketchView.cpp):
  // the widget itself, its signals relayed, the overlay as a paint layer of
  // the view, the camera's ray at a continuous position (its UnProject), the
  // camera as a key, and a turn to the sketch plane that keeps no camera.
  QWidget& viewWidget() override { return *this; }
  const QWidget& viewWidget() const override { return *this; }
  SketchViewSignals& viewSignals() override;
  std::unique_ptr<SketchViewLayer> addSketchLayer(const QString& name, std::function<void(QPainter&)> paint,
                                                  QObject* owner) override;
  std::optional<std::pair<gp_Pnt, gp_XYZ>> sketchRayF(const QPointF& position) const override;
  QString sketchCameraKey() const override;
  void lookAtSketch() override;
  QString revealSketchPoints(const std::vector<gp_Pnt>& points, bool fit) override;

  // Turns to look at the sketch plane; restoreCamera() returns to the view
  // saved when `saveCamera` was set. Entering a 2D sketch (`saveCamera`)
  // activates the 2D projection rule and shows
  // the sketch's origin in the middle of the free area while the view shows
  // nothing, or only sketches with the origin in the free area; else, and
  // for Look At, what that middle showed stays there, on the plane
  // (mitcad#738). `face`, the faces the sketch lies on (placed in the
  // design; null for a plane), keeps a face seen at a steep angle in view
  // as a sketch on it starts (mitcad#772): when what the middle showed is,
  // on the plane, on none of them, the middle of their box is shown there
  // instead. Logged "Sketch plane centred on the origin: origin at x,y; free
  // area centre at x,y" ("on the view's middle", "on the sketch's face"),
  // in window coordinates. The view moves there as the other camera moves
  // do (moveCamera, mitcad#4293): with Smooth view transitions on it glides
  // there ("Sketch view glide started", then "Sketch view glide ended: n
  // frame(s) between the views"), otherwise it jumps; the logs give the
  // camera it goes to, also while it glides.
  void lookAtSketchPlane(bool saveCamera = true, const TopoDS_Shape& face = TopoDS_Shape());
  // Entering a 2D sketch (mitcad#5163, GitHub mitcad/Mitcad#1687): always
  // saves the camera that restoreCamera() puts back and activates the 2D
  // projection rule; turns to the plane as lookAtSketchPlane(true, face)
  // only when `turn` is set (Preferences › Sketch › Look at the sketch
  // plane when a sketch opens) or when the plane is seen within 10° of
  // edge-on from the view (kSketchEdgeOnDegrees), so that it can be drawn
  // on ("Sketch view turned: plane seen edge-on"). Otherwise the eye,
  // target and up stay as they are, without a glide ("Sketch view kept:
  // the preference is off"); only the projection follows the 2D rule.
  void beginSketchView(const TopoDS_Shape& face, bool turn);
  static constexpr double kSketchEdgeOnDegrees = 10.0;
  // Input to the sketch (a press, a wheel step, a key) while the view
  // glides into it ends the glide at its end first, so that the input
  // works on the sketch's view (mitcad#4293); any other glide is left as
  // it is.
  void endSketchGlideForInput() override;
  // A 3D sketch uses the model projection without restoring a saved view.
  void useModelCameraProjection();
  // Puts the saved view back in the view's aspect now, with the height it
  // showed (mitcad#1996: the window may have been resized in the sketch).
  void restoreCamera();
  // Drops the view lookAtSketchPlane saved: the camera stays where it is,
  // an animation ended at its end (mitcad#1592: a 3D sketch, also one
  // converted from a 2D sketch, is left with the view the user had in it).
  void keepCamera();
  // The view lookAtSketchPlane saved (null: none), and putting it back:
  // a sketch that changes editors (2D and 3D) keeps the view it was opened
  // from (mitcad#1592).
  occ::handle<Graphic3d_Camera> savedCamera() const { return m_savedCamera; }
  void setSavedCamera(const occ::handle<Graphic3d_Camera>& camera) { m_savedCamera = camera; }
  // Fits what the view shows, on the next frame; with nothing to fit (an
  // empty design's origin is hidden), frames the origin (setOriginBox).
  // A camera glide still running ends at its end first, so the fit holds.
  void fitAll();
  // Preferences › Sketch › Fit zoom (mitcad#3214): a fit just made (a
  // pending one is made first) zoomed by `factor` (2: twice as large, 0.5:
  // half) about what the middle of the free area shows, the fitted centre.
  void zoomFitted(double factor);
  // View › Zoom to Scale… (mitcad#5164, view/ZoomToScale.cpp): the camera
  // zoomed so that the view's height spans `height` mm of the model (in
  // perspective at the target's depth, as visibleSize), about what the
  // middle of the free area shows, as zoomFitted zooms; a turntable stops,
  // a glide, a wheel's zoom and a pending fit are made first. False when the
  // view has no camera or the height is no positive number.
  bool zoomToVisibleHeight(double height);
  // The view's size in device pixels (the OCCT window's); empty before the
  // view has one.
  QSize viewPixelSize() const;
  // A new, empty design (mitcad#1000): on the next frame, the view of the
  // origin planes' box at the same share of the view's height whatever the
  // view's size, logged "View: new design framed, scale <mm> mm per view
  // height at <w>x<h>". A resize keeps the visible height. It looks from
  // the front right and above, Z up, whatever the view looked at before:
  // `defaultView`, the default view a few degrees off the isometric one
  // (view/DefaultView.hpp, mitcad#1698), logged "View: new design looks
  // along <x>,<y>,<z>, up <x>,<y>,<z>; the origin at <x>,<y>, the free
  // area's centre at <x>,<y>" (window coordinates, mitcad#1809); otherwise
  // the exact isometric view (MITCAD_NEW_DESIGN_VIEW=0).
  void frameNewDesign(bool defaultView);
  // The box the origin planes take when shown: what a fit frames when the
  // view shows nothing to fit (mitcad#1000).
  void setOriginBox(const Bnd_Box& box) { m_originBox = box; }
  // How the design's origin is drawn (Preferences › Display › Origin
  // planes, mitcad#1748, view/OriginPreference.hpp). `onScreen` (Size
  // Screen): every object of a root origin datum (its plane, axis or point,
  // and their highlights; isOriginItem) is drawn with a zoom-persistent
  // transform at the origin, its shape in device pixels, so that it keeps
  // its size on the screen at any zoom; `corner` (Style Corner): the origin
  // axes drawn as solid lines in the axes' colours. The caller draws the
  // datums and highlights anew afterwards.
  void setOriginLook(bool onScreen, bool corner);
  bool originOnScreen() const { return m_originOnScreen; }
  // A root origin datum's item (a plane, axis or point of the design's
  // own origin, `xy` … `origin`, no occurrence).
  static bool isOriginItem(const SelectionItem& item);
  // Where a construction plane or axis kept at a size on the screen (Keep
  // Screen Size, mitcad#4634) is drawn, its item's owner and occurrence as
  // setDatums last drew it; none for any other item. Its highlights take
  // the same zoom-persistent scale about that point.
  std::optional<gp_Pnt> screenDatumAnchor(const SelectionItem& item) const;
  // Millimetres of the model per logical pixel of the view near a point
  // (along the camera's up).
  double modelPerPixel(const gp_Pnt& at) const;
  // For UI tests (mitcad#1748): the XY origin plane as drawn now, logged
  // "View origin planes: <screen|model> size, <corner|centred> style; XY
  // <mm> mm a side, <px> px across on the screen" when it changed (each
  // time the camera rests and after setDatums): its square's side in the
  // model and the largest distance between its corners in the window,
  // through the persistence OCCT applies.
  void logOriginSize();
  // "View plane color: default, <n> planes in <#fill>" or "View plane
  // color: <#rrggbb>, <n> planes in <#fill> outlined <#outline>" when it
  // changed (setPlaneColor, setDatums): the fill and the outline as the
  // first plane of the active component is drawn (mitcad#4680).
  void logPlaneColor();
  // Fits the view to a box (model coordinates) as Fit fits everything:
  // along the current view direction, with Fit's margin, in the part of the
  // view no card covers; at once (mitcad#405). A glide still on its way ends
  // where it was going first (mitcad#7103).
  void frameBox(const Bnd_Box& box);
  // Moves the view sideways, as little as it takes, so that a box (model
  // coordinates: a part just placed) is out from under the panels floating
  // over the view (mitcad#656); false when it is clear already. Logged
  // "View moved dx,dy px: the part clear of the panels".
  // With `fit`, a box larger than the free area is fitted into it
  // (frameBox: zoomed out).
  bool bringClearOfPanels(const Bnd_Box& box, bool fit = false);
  // Moves the camera by `move` (model coordinates, mm) at once, its
  // direction and zoom kept, so that a point moved by `move` keeps its
  // place on the screen (mitcad#1948: the geometry a sketch's first
  // dimension scaled stays where it was drawn). Ends a running camera
  // animation first; nothing for a move of no length or not finite.
  void shiftView(const gp_Vec& move) override;
  // Shows a box (model coordinates: what a feature command started from a
  // sketch works on, mitcad#1227) inside the free area and off the view
  // cube: one that reaches outside, under a card, the ribbon or the cube,
  // is fitted into that area at once, as frameBox fits; false when it was
  // there already. Logged "View for <what>: kept|fitted; the box at
  // x0,y0 to x1,y1, the area at x0,y0 to x1,y1 (inside|outside)", in
  // window coordinates.
  bool showInFreeArea(const Bnd_Box& box, const QString& what);
  // Moves the view sideways, as little as it takes and never zoomed, so
  // that a box (model coordinates: the origin planes Create Sketch offers,
  // mitcad#1990) that a card over the view or the view cube covers part of
  // lies in the free area below the cube, where a click on what it holds
  // reaches the view: in the Floating layout the view is framed beside the
  // Browser's card, and Create Sketch's command card then came over the
  // XY plane's square. Left as it is, false, when it is there already,
  // when no part of it is in the view (the user looks elsewhere) or when it
  // is larger than that area. Logged "View for <what>: moved dx,dy px; the
  // box at x0,y0 to x1,y1, the area at x0,y0 to x1,y1" in window
  // coordinates, the box where the move puts it.
  bool panClearOfCards(const Bnd_Box& box, const QString& what);
  // The box of the bodies shown as placed (not previews, ghosts, datums,
  // sketches or the grid); void when none is shown. With `within`, of those
  // that reach into that box.
  Bnd_Box bodiesBox(const Bnd_Box* within = nullptr) const;
  // The box a picture of the design frames (view/FarGroupsView.cpp): the
  // shown bodies', without those Fit leaves out as absurdly far from the
  // rest. The turntables turn about it (mitcad#7100); Render All Shots'
  // standard views, a library component's preview and ui_camera's frame
  // "shown" take it, too (mitcad#7847). `leavesOut` says whether it leaves
  // any out.
  Bnd_Box framedBodiesBox(bool* leavesOut = nullptr) const;
  // What is shown in groups that no view can show together, their boxes,
  // the one a fit frames first; empty for one group, as nearly every design
  // is (mitcad#7093, view/FarGroupsView.cpp).
  std::vector<Bnd_Box> shownGroups() const;
  // The same as the view follows them: taken again only when the bodies
  // changed or the view was fitted. View > Rendered goes by them, too
  // (mitcad#7852).
  const std::vector<Bnd_Box>& viewGroups();
  // Where a command's see-through previews are in the view, in widget
  // coordinates: the box of its new and tool bodies and of its preview
  // shape, projected; empty when none is shown (UI tests, mitcad#1575).
  QRectF previewScreenBox() const;
  // The view's frame without those previews (UI tests, mitcad#1575: what
  // lies behind them, to tell its lines from their own steps); they are
  // shown again at once.
  QImage grabWithoutPreviews();
  // QOpenGLWidget's grabFramebuffer(), hidden here: an empty image after a
  // graphics reset the view could not recover from (mitcad#5587), so that
  // a version's preview, a comment's picture or a save never reads from
  // the lost context.
  QImage grabFramebuffer();
  // The same drawn in full, also where a slow view shows a lighter frame of a
  // motion that just ended (view/MotionRelief.hpp): the UI tests' pictures
  // and pixels (W-352).
  QImage grabInFull();
  // The same without the frame rate line (mitcad#7962), for a picture of the
  // view that goes elsewhere: a thumbnail, a comment's, an assistant's.
  QImage grabPicture();
  // The model moves in the next frame, not the camera (a drag, a playback, a
  // simulation): the frame rate line counts that frame (mitcad#7962). Asks
  // for no frame.
  void noteModelMoves();
  // For UI tests (mitcad#1575): false draws see-through previews
  // double-sided again, as before the fix, so that a test can show its
  // check would catch the old look; the bodies are drawn anew.
  void setSeeThroughCulling(bool on);
  // Ends a camera animation at its end and makes a pending fit now, so that
  // camera() and the next frame are where the view is going (live MCP's
  // replies and screenshots, mitcad#405).
  void settleCamera() override;

  // Live MCP's scene-aware navigation (mitcad#3224, GitHub
  // mitcad/Mitcad#934; view/CameraMotionView.cpp, docs/mcp.md
  // "Scene-aware navigation").
  //
  // What moved the camera, as the camera resource names it: the user's
  // navigation (a mouse drag, the wheel, a trackpad, the arrow keys, the
  // orientation cube's drag, a 3D mouse), a projection change, the view's
  // resize, an MCP connection's ui_camera, or anything else (a view
  // command, an animation, a fit: Command).
  enum class CameraCause { Command, Mouse, Projection, Resize, Mcp };
  // The cause of the camera's change that the next drawn frame shows
  // (`connection`: an MCP connection's id with Mcp); a frame that draws the
  // camera moved without one names Command. Every drawn frame takes it.
  void noteCameraCause(CameraCause cause, const QString& connection = QString());
  // One more for every drawn frame whose camera (eye, target, up, scale,
  // projection, field of view) differs from the frame before; with the
  // cause and the MCP connection of the last change. cameraChanged() says
  // when it grew.
  quint64 cameraRevision() const { return m_cameraChanges; }
  CameraCause cameraCause() const { return m_cameraCauseShown; }
  const QString& cameraCauseConnection() const { return m_cameraCauseShownConnection; }
  static QString cameraCauseName(CameraCause cause);

  // ui_camera's stream of poses (`motion`): a pose waits for the next frame,
  // which applies only the latest one (view/LatestPose.hpp), at once and
  // without an animation. While a stream runs the view moves as during a
  // 3D mouse motion: Perspective with Orthographic Faces stays perspective
  // (outside a 2D sketch) until the stream ends. Its first pose stops an
  // animation and View › Turntable. `connection` is the MCP connection
  // that sent it; a pose of another one takes the stream over.
  struct CameraMotionCounts {
    quint64 pose = 0;      // this pose's number in the stream (0: none)
    quint64 applied = 0;   // the number of the last pose a frame applied
    quint64 submitted = 0; // the poses of the stream
    quint64 drawn = 0;     // the poses frames applied
    quint64 coalesced = 0; // the poses replaced before a frame took them
    quint64 frames = 0;    // the frames drawn while the stream ran
  };
  CameraMotionCounts moveCameraMotion(const CameraState& pose, const QString& connection);
  // Ends the stream: applies a pose still waiting (or `pose`, which
  // replaces it) at once, then settles the view as at the end of a 3D mouse
  // motion: Perspective with Orthographic Faces takes the projection its
  // direction gives again and the layout grid is laid for the view. Logs
  // "MCP camera motion ended: …". Without a stream, `pose` is applied as
  // a single ui_camera set.
  CameraMotionCounts endCameraMotion(const std::optional<CameraState>& pose, const QString& why);
  // Ends the stream if `connection` runs it (its client disconnected, or
  // went on in another design): what it applied stays.
  void endCameraMotionOf(const QString& connection, const QString& why);
  bool cameraMotionActive() const { return m_cameraMotion.active; }
  const QString& cameraMotionConnection() const { return m_cameraMotion.connection; }
  // What a partial pose of the stream builds on: the pose waiting for a
  // frame, else the camera where it is going (pendingCamera).
  CameraState cameraMotionBase() const;

  // A model point under a point of the view, read-only (ui_pick): the line
  // of sight through `x`, `y` in the view's normalized coordinates (the
  // middle 0, 0; the lower left -1, -1; the upper right 1, 1) cast exactly
  // against the shown bodies' faces as placed (only the isolated ones while
  // the design isolates some; not previews, ghosts, datums, sketches or the
  // grid), which neither the selection nor the hover nor the picking rules
  // of a sketch or a command change. In a perspective view only what lies
  // in front of the eye. Each hit: the point, the face's normal out of the
  // material there, the body and its occurrence, its box as placed, and
  // its distance from the eye along the view direction (mm). Nearest first;
  // with `first` only the nearest. `accept` (when given) keeps only the
  // bodies it accepts: the others neither hit nor hide.
  struct ViewHit {
    gp_Pnt point;
    gp_Dir normal;
    std::string uid;
    std::string occurrence;
    Bnd_Box bounds;
    double distance = 0.0;
  };
  std::vector<ViewHit> pickAt(double x, double y, bool first,
                              const std::function<bool(const std::string& uid, const std::string& occurrence)>&
                                  accept) const;
  // The exact box of the shown bodies as placed (those bodiesBox takes),
  // void when none is shown, and how many there are (ui_bounds).
  Bnd_Box shownBounds(int* count = nullptr) const;
  // The perspective camera's vertical field of view, degrees. Setting it
  // (the MCP ui_camera's fov) sets the field of view in force, the
  // perspective one or Anaglyph 3D's, until a focal length changes, and
  // keeps the height at the target (mitcad#1717).
  double fieldOfView() const;
  void setFieldOfView(double degrees);
  // Looks at a plane from the side its normal points to, `up` upwards
  // (Look At; U3): turnToFace, fitted or at the view's zoom.
  void lookAlong(const gp_Dir& normal, const gp_Dir& up);
  // The arrow keys' turn (mitcad#1211, view/CameraTurn.hpp): the camera
  // round to the right by `right` degrees about the view's up (Z with a
  // constrained orbit), then upwards by `up` degrees about the view's
  // right, about the mouse orbit's centre; the zoom is kept.
  void turnView(double right, double up);
  // The orbit's center (mitcad#1791, view/OrbitCenterView.cpp). A fixed
  // center, set from the view's context menu (Set Orbit Center Here),
  // which every orbit turns about until it is cleared: the mouse's and the
  // trackpad's, the orientation cube's drag and the arrow keys (the 3D
  // mouse keeps its own); a marker shows it while it is set. Pan and zoom
  // keep it; MainWindow clears it when another design is opened. Logs
  // "Orbit center set at x y z" or "Orbit center cleared".
  void setOrbitCenter(const std::optional<gp_Pnt>& at);
  const std::optional<gp_Pnt>& orbitCenter() const { return m_orbitCenter; }
  // The model point under the right click that asked for the context menu
  // at `global` (picked as a hover picks, the nearest thing shown under
  // the cursor), none over empty space or for another menu.
  std::optional<gp_Pnt> contextMenuPoint(const QPoint& global) const;
  // The keys held at the press of the right click that asked for the last
  // context menu (mitcad#8194: with Shift, the Object snap menu of a sketch's
  // point prompt).
  Qt::KeyboardModifiers contextMenuKeys() const { return m_contextMenuKeys; }
  // The point the last orbit or turn turned about (UI tests).
  const std::optional<gp_Pnt>& lastOrbitPivot() const { return m_lastOrbitPivot; }
  // The isometric home view, fitted.
  void lookHome();

  // Position of a model point in the widget (logical pixels), for tests.
  QPoint toWidget(const gp_Pnt& point) const;
  // The same without rounding, for drawing over the view.
  QPointF toWidgetF(const gp_Pnt& point) const override;
  // A point of a plane datum that faces the viewer, away from the others.
  // With `corner`, of a square drawn from the origin into the quadrant of
  // the positive model axes in it (cornerPlanePickCandidates).
  gp_Pnt planePickPoint(const gp_Pnt& origin, const gp_Dir& normal, double size, bool corner = false) const;
  // Points of a plane datum drawn in the Corner style (mitcad#1748): its
  // square from the origin along the positive ways of the two model axes
  // in it, `size` a side; its middle first, then nearer one axis or the
  // other, then nearer the origin and nearer the far corner.
  std::vector<gp_Pnt> cornerPlanePickCandidates(const gp_Pnt& origin, const gp_Dir& normal, double size) const;
  // Points of a plane datum in the order a click is best tried at; with
  // `offDiagonals`, points off its diagonals instead, which an axis seen
  // along a diagonal does not cover (a placement input puts the planes
  // behind the axes, mitcad#656).
  std::vector<gp_Pnt> planePickCandidates(const gp_Pnt& origin, const gp_Dir& normal, double size,
                                          bool offDiagonals = false) const;
  // The camera's up direction (manipulators measure the zoom along it).
  gp_Dir viewUp() const;
  // The direction the camera looks along, from the eye to the model.
  gp_Dir viewDirection() const;
  // What a click at a widget position would pick now, if anything, with
  // where it hits.
  std::optional<SelectionItem> itemAt(const QPointF& position);
  // itemAt for a click made with these keys (mitcad#8142): with Alt the whole
  // body or component, also when the keys are up again.
  std::optional<SelectionItem> itemAtKeys(const QPointF& position, Qt::KeyboardModifiers keys);
  // The hover picked again, in the next frame, where the pointer rests (a
  // widget position): what was detected there is gone once the shapes drawn
  // were replaced, and a pointer that rests sends no move that would pick it
  // again (mitcad#6235). `hovered` and `hoverMoved` tell what is there, also
  // at the point told last. Nothing out of the view, under a card or while
  // the view is navigated.
  void pickHoverAgain(const QPointF& position);
  // Whether the last click picked nothing (the view's detection may have
  // been cleared under a resting pointer, as while a preview is shown).
  bool clickPickedNothing() const { return m_clickPickedNothing; }
  // Everything under a widget position that the filter takes, the item a
  // click picks first. With `wanted`, the items after the first only where
  // it takes the first one (mitcad#6227: a place in a dense assembly has over a
  // thousand items, each named for the list).
  std::vector<SelectionItem> itemsAt(const QPointF& position,
                                     const std::function<bool(const SelectionItem&)>& wanted = {});
  // Whether a click at a widget position is the view's own (mitcad#899):
  // it would pick a precise target there now (an edge, a vertex, a sketch
  // curve, point or text, a datum axis or point; not only an area such as
  // a face or a profile), or a body edge or vertex of the filter's kinds is
  // under it that the finer test refuses (behind faces, which Shift
  // picks). Sketch mode's axes take only the clicks that are not.
  bool claimsClick(const QPointF& position) override;
  // For UI tests: a point in the widget where a click picks each face,
  // edge or vertex of the shown bodies that the filter takes, and one for
  // each whole body it takes (only those a click there would pick).
  // Candidate probes move OCCT's detected owner. Wait for navigation and
  // pending pointer selection to finish before probing, even for logging.
  bool pickPointsReady() const;
  // `wanted`, when given, names the items to find a place for: no other is
  // tested or tried at its points (mitcad#5736: a UI test of a large
  // assembly asks for the few it clicks, loggedPlacesWanted()).
  using PlaceWanted = std::function<bool(const SelectionItem&)>;
  std::vector<std::pair<SelectionItem, QPoint>> pickPoints(SelectFilter kinds, const PlaceWanted& wanted = {});
  // The same for what the filter's kinds take but its finer test refuses
  // (mitcad#474: the faces Create Sketch cannot sketch on). It searches
  // what the test takes first, pickPoints(kinds, wanted), and gives that in
  // `taken` when asked (mitcad#5772: Create Sketch's list searched it a
  // second time before).
  std::vector<std::pair<SelectionItem, QPoint>>
  refusedPickPoints(SelectFilter kinds, const PlaceWanted& wanted = {},
                    std::vector<std::pair<SelectionItem, QPoint>>* taken = nullptr);
  // What the last pickPoints() cost, for the UI tests' logs (mitcad#5736):
  // the items of its kinds, those wanted and those its test and filter
  // take, the view's picks at new pixels and at pixels picked before in
  // it, and the milliseconds in all, in the picks and in the items' tests.
  // Of the view picks (mitcad#5772): the milliseconds of the selector's
  // own picks, the edges' sight tests (which part of an edge a pick hit,
  // a line of sight through the bodies) and their milliseconds, and the
  // pixels whose owners came from refusedPickPoints()'s first search. And
  // the most owners a pick found under its pixel, and of the selector's
  // picks the search trees built in them with their milliseconds and the
  // milliseconds of ordering what was found (PickWork, mitcad#5877).
  struct PickPointsCost {
    int items = 0;
    int wanted = 0;
    int taken = 0;
    int picks = 0;
    int pixelsAgain = 0;
    qint64 totalMs = 0;
    qint64 picksMs = 0;
    qint64 testsMs = 0;
    qint64 selectorMs = 0;
    int sightTests = 0;
    qint64 sightMs = 0;
    int sharedPicks = 0;
    int mostUnderPixel = 0;
    int trees = 0;
    qint64 treesMs = 0;
    qint64 orderingMs = 0;
    qint64 selectorNs = 0; // summed while the search goes on
    qint64 treesNs = 0;
    qint64 orderingNs = 0;
    qint64 sightNs = 0;
  };
  const PickPointsCost& lastPickPointsCost() const { return m_pickPointsCost; }
  // The items whose logged pick places a UI test asks for: those with a
  // line ("Pick face <owner>/<name> at ", "Pick occurrence face
  // <owner>/<name> in <path> at ", the place left out) that the regular
  // expression MITCAD_LOG_PICKS_ONLY matches; all (an empty function)
  // without it (mitcad#5736). The expression, for the log; empty for all.
  static PlaceWanted loggedPlacesWanted();
  static QString loggedPlacesPattern();
  // Invert Selection (mitcad#2647): every item of `kinds` that the view
  // shows and could pick (faces, edges and vertices of the shown bodies,
  // the bodies, sketch curves and points, profiles, datums), wherever it is
  // in the view, each once, in a fixed order (by occurrence and owner, a
  // body's faces, edges and vertices in its own order). Hidden and isolated
  // items are not shown, so not listed; neither are the highlights' own
  // objects nor what a command's preview draws unpickable. `asPicked` also
  // applies the pick filter and its finer test as a window selection would
  // (the kinds the filter takes, the scope's rows, a command input's test);
  // without it only `kinds` decides. None while picking is suspended.
  Selection shownItems(SelectFilter kinds, bool asPicked) const;
  // What the last click hit of the filter's kinds that the finer test
  // refused, when the click picked nothing (mitcad#474: Create Sketch says
  // why a face cannot take a sketch); once per click.
  std::optional<SelectionItem> takeRefusedClick();
  // Whether a widget position (logical pixels, as clickPosition) is empty
  // space (mitcad#5069: Measure's click that clears its picks): no card
  // over the view covers it, and nothing the view picks now lies under it
  // (the model point a middle double-click's "empty space" asks for,
  // modelPointAt; not the cube or what keeps its place on the screen). The
  // hover picks again afterwards.
  bool emptySpaceAt(const QPointF& position);
  // Whether the last click was a double click's second one, as the system
  // classed its events by their own times (Qt's MouseButtonDblClick): not
  // by when the app got round to the click's pick, which comes later under
  // load (mitcad#2189).
  bool clickWasDoubleClick() const { return m_clickDoubleClick; }
  // Whether the click numbered `click` (picked, clickedAt) was a double
  // click's second one, as clickWasDoubleClick says at its pick: a pick
  // handled later than the next click's release (queued under load) is
  // still told by its own number (mitcad#5278: Project's loop).
  bool clickWasDoubleClick(quint64 click) const { return click != 0 && click == m_doubleClickSerial; }
  // Where the last click was released, in the view's logical pixels (as
  // toWidgetF places a point): the double-click that opened an edit
  // (mitcad#4637).
  QPointF clickPosition() const { return m_clickPosition; }
  // What the last click would have taken of the filter's kinds without the
  // finer test, whatever it picked (mitcad#844: a plane behind the model
  // picked where a face the test refuses lies in front of it); nothing
  // without a test or where a card covers the view.
  std::optional<SelectionItem> untestedClickItem();
  // The OpenGL version string (with the driver's version), once the view
  // is initialised; for error reports (mitcad#61).
  QString glVersion() const { return m_glVersion; }
  // GL_RENDERER, as glInitialized gives it; empty before.
  QString glRenderer() const { return m_glRenderer; }

  // A popup or native control can consume the pointer's release. End its
  // interaction without turning the interrupted drag into a selection.
  void cancelPointerInteraction() override;

  // The pick list (mitcad#1703, view/PickListView.cpp): a left press held
  // still for about half a second opens a list beside the pointer of
  // every item under it that the filter takes, nearest first, named by
  // `names` (the main window's words, pickListText; without it the kind
  // alone). Hovering a row highlights its item; a click on a row reports it
  // as a click on it would (clickedAt, picked) with the keys held then.
  // Logged as "Pick list at x,y: n items: <item> [<words>]; ...", one
  // "Pick list row <n> <item> [<words>] at x,y" a row, "Pick list hover
  // <item>", "Pick list chose <item> [<words>]" and "Pick list closed: <why>".
  void setPickListNames(std::function<QString(const SelectionItem&)> names);
  // The list's rows while a click takes whole things that the view has no
  // items of (InputDef::wholeThings, mitcad#7845): `at` gives those at each
  // item under the pointer, each listed once by its `name`, and a hovered
  // row is shown by `hovered`, an invalid item when none is. Nullopt: the
  // items themselves.
  struct PickListThings {
    std::function<Selection(const SelectionItem&)> at;
    std::function<QString(const SelectionItem&)> name;
    std::function<void(const SelectionItem&)> hovered;
  };
  void setPickListThings(std::optional<PickListThings> things);
  bool pickListOpen() const;
  // `item` reported as a click on it at `position` (widget pixels) would
  // report it (clickedAt, picked) with `modifiers` held: a pick list's
  // chosen row (this view's, and sketch editing's, mitcad#2957).
  void clickItem(const SelectionItem& item, const QPointF& position, Qt::KeyboardModifiers modifiers) override;
  // Whether click number `click` (clickedAt's and picked's) named its item
  // by clickItem (a pick list's chosen row) rather than hit it at its
  // position: what lies in front of it there was listed apart and passed
  // over (mitcad#3340: Create Sketch's plane behind a face). False for 0.
  bool clickNamedItem(quint64 click) const { return click != 0 && click == m_namedClick; }

signals:
  void documentVisibilityChanged(bool visible);
  // A key of a test flight pressed or released in the view, and the
  // keyboard lost to another widget or window (mitcad#6077).
  void flightKey(int key, bool pressed);
  void flightKeysLost();
  void badgeWidthChanged();
  void glInitialized(const QString& renderer);
  void glFailed(const QString& message);
  // The view was rebuilt after a graphics driver reset (mitcad#3319): the
  // status line's message.
  void glRecovered(const QString& message);
  // A graphics driver reset was found (mitcad#5587), before the view tries
  // to recover from it: every open design's recovery copy is written then
  // (a direct connection, within the frame), so that a hang or a crash
  // after it loses nothing. Again when the view says that its graphics are
  // lost (glFailed), just before it (mitcad#5863): an attach or a frame may
  // fail without a reset found.
  void graphicsReset();
  // A frame was drawn (the camera may have moved): drawings over the view
  // follow.
  void viewChanged();
  // What the view shows changed (not its camera, nor what follows the
  // pointer alone): the other panes of Multiple Viewports follow
  // (mitcad#7663).
  void sceneContentChanged();
  // The panels floating over the view moved or changed size
  // (`setCoveredRects`): what keeps clear of them (a drawing) follows.
  void coveredChanged();
  // The free area for the view's overlays changed (`setOverlayInsets`): the
  // version watermark (mitcad#1209) follows.
  void overlayInsetsChanged();
  // The sketch's badge block moved, came or went (setBadgeArea): the
  // version watermark keeps clear of it (mitcad#5568).
  void badgeAreaChanged();
  // The cube's corner changed its size (setCubeScale): the floating layout
  // moves the upper right cards below it.
  void cubeAreaChanged();
  // A click (window false) or a window selection; empty when the click hit
  // nothing. Emitted while the view paints: connect queued. `click` is the
  // click's number (clickedAt's, 0 for a window): its two reports are one
  // click (mitcad#1713).
  void picked(const mitcad::Selection& items, Qt::KeyboardModifiers modifiers, bool window, quint64 click);
  // What a click would pick changed as the mouse moved (invalid when
  // nothing), for drawings over the view that show it more boldly than
  // OCCT's highlight, whose lines are one pixel wide on macOS. Emitted while
  // the view paints: connect queued.
  void hovered(const mitcad::SelectionItem& item);
  // The point under the mouse moved on what a click would pick: the item
  // with `at` where the mouse is now (in its component's coordinates), or
  // an invalid item when the mouse left the view (mitcad#417: BUILD shows
  // an end click's part before the click). Emitted while the view paints:
  // connect queued.
  void hoverMoved(const mitcad::SelectionItem& item);
  // The mouse moved over the view without a button held, at a widget
  // position, wherever it is (mitcad#1196: a command's preview on a chosen
  // plane follows it); pointerLeft when it left the view or went over a
  // panel floating over it. Emitted from the mouse's events.
  void pointerMoved(const QPointF& position);
  void pointerLeft();
  // A click (no window selection, not on the orientation cube or a panel
  // over the view) at a widget position, with the keys held, emitted just
  // before `picked` reports what it picked (mitcad#1196: a command that
  // takes the click on a plane). Emitted while the view paints: connect
  // queued. `click` numbers the clicks, and `picked` that follows carries
  // the same number and `items` (mitcad#1713: a receiver of both takes the
  // click once, in whatever order and after whatever wait they come).
  void clickedAt(const QPointF& position, Qt::KeyboardModifiers modifiers, quint64 click,
                 const mitcad::Selection& items);
  // A click made while a job holds picking is kept for the job's end
  // (setKeepsBusyClicks, mitcad#7526). Emitted while the view may paint.
  void clickKept();
  // The clicks kept while a job held picking (setKeepsBusyClicks) are
  // dropped: no pick of theirs follows (mitcad#7012).
  void suspendedClicksDropped();
  // A right click; `item` is what lies under the mouse (invalid if nothing).
  void contextMenuRequested(const QPoint& globalPosition, const mitcad::SelectionItem& item);
  // A right click on the orientation cube.
  void orientationCubeMenuRequested(const QPoint& globalPosition);
  // The camera came to rest after it moved (logged as "Camera direction ...").
  void cameraRested();
  // A navigation of the view ended (isNavigating()): the camera is where the
  // user left it.
  void navigationFinished();
  // showForPick's view is at rest and follows the panels no more
  // (mitcad#7326).
  void pickSettled();
  // The application's palette or the view's own changed (a dark or light
  // mode; one change may come as both): what depends on it outside the
  // view follows.
  void themeChanged();
  // The background turned from light to dark or back (backgroundDark()):
  // drawings over the view that log their tone follow (mitcad#633).
  void backgroundToneChanged();
  // setBodies() changed what is shown.
  void bodiesChanged();
  // Shift went down or up while a selection scope is set (setPickScope).
  void shiftChanged(bool held);
  // setNavigation() applied new settings (the 3D mouse's among them).
  void navigationChanged();
  // The orientation cube's arrows for native controls (shownCubeArrows)
  // appeared, moved or went.
  void cubeArrowsChanged();
  // The user's navigation moved the camera (mitcad#2369): `action` is
  // "orbit", "pan" or "zoom" as the active scheme bound the gesture (a mouse
  // drag, the wheel, a trackpad scroll or pinch, the orientation cube's
  // drag; an arrow key's turn is an orbit). A press without a move emits
  // nothing; camera commands and animations (Front View, Fit) neither.
  // Emitted at each frame that moves it, while the view paints: connect
  // queued.
  void viewNavigated(const QString& action);
  // View › Turntable turned the view on or stopped (mitcad#3249): the
  // command's check follows.
  void turntableChanged(bool on);
  // A drawn frame showed the camera moved (cameraRevision grew; once per
  // frame at most): live MCP's camera resource follows (mitcad#3224).
  // Emitted while the view paints: connect queued.
  void cameraChanged();
  // A mouse gesture was released in a direction whose command is
  // available (mitcad#3225, setMouseGestureHooks): emitted once, from the
  // release; connect queued, so that the view's input has ended.
  void mouseGestureCommand(const QString& id);
  // A still middle click the window takes as its OK (mitcad#4136,
  // setMiddleClickAccepts): emitted once, from the release; connect
  // queued, so that the view's input has ended.
  void middleClickAccepted();

protected:
  // Shift anywhere in the window widens a scope's clicks (setPickScope).
  bool eventFilter(QObject* watched, QEvent* event) override;
  // A modal dialog that opens meanwhile (a long computation's progress, P7)
  // takes the release of a button held down: the view lets go of it then.
  bool event(QEvent* event) override;
  void initializeGL() override;
  void paintGL() override;
  void resizeGL(int width, int height) override;
  void mousePressEvent(QMouseEvent* event) override;
  void mouseReleaseEvent(QMouseEvent* event) override;
  void mouseMoveEvent(QMouseEvent* event) override;
  void wheelEvent(QWheelEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;
  void keyReleaseEvent(QKeyEvent* event) override;

  void handlePanning(const occ::handle<V3d_View>& view) override;
  // The orbits and zooms OCCT applies from the input: viewNavigated when
  // they move the camera (mitcad#2369).
  void handleOrbitRotation(const occ::handle<V3d_View>& view, const gp_Pnt& point, bool lockZUp) override;
  void handleZoom(const occ::handle<V3d_View>& view, const Aspect_ScrollDelta& params, const gp_Pnt* point) override;
  void handleViewRedraw(const occ::handle<AIS_InteractiveContext>& context,
                        const occ::handle<V3d_View>& view) override;
  void contextLazyMoveTo(const occ::handle<AIS_InteractiveContext>& context,
                         const occ::handle<V3d_View>& view, const NCollection_Vec2<int>& point) override;
  // The hover's pick (MoveTo), held back while the camera is navigated
  // (hoverHeldBack, mitcad#3481) and asked again where the pointer rests
  // once the navigation ended (resumeHover).
  void handleDynamicHighlight(const occ::handle<AIS_InteractiveContext>& context,
                              const occ::handle<V3d_View>& view) override;
  // The window selection's rubber band drawn in the look of its direction
  // (mitcad#5419, view/WindowBoxLook.hpp): solid to the right, dashed to the
  // left, in the selection's colour, switching as the pointer passes the
  // press point.
  void handleSelectionPoly(const occ::handle<AIS_InteractiveContext>& context,
                           const occ::handle<V3d_View>& view) override;
  // The window's corners in the order from which OCCT's apply reads the
  // direction chosen at the release (mitcad#5997): to the left, crossing.
  void orderWindowCorners(bool crossing);
  // A window released whose pick still waits for its frame, applied now, as
  // that frame would have (mitcad#6244): a left press sets the state it is
  // picked with (its direction, its keys, that it is a window) for the
  // press's own click or drag. Nothing without one. `before`: what comes
  // next, for the log.
  void applyPendingWindow(const QString& before);
  // Likewise a click released (mitcad#7012).
  void applyPendingClick(const QString& before);
  void OnSelectionChanged(const occ::handle<AIS_InteractiveContext>& context,
                          const occ::handle<V3d_View>& view) override;
  // What OCCT's orbits (the mouse's, the trackpad's, the orientation
  // cube's drag) turn about as they start (mitcad#1791, orbitPivot).
  gp_Pnt GravityPoint(const occ::handle<AIS_InteractiveContext>& context, const occ::handle<V3d_View>& view) override;

private:
  // Headless UI tests (MITCAD_TEST_HEADLESS): the hidden view logs its
  // laid-out "View area" when its parent's layout places it.
  void watchHeadlessParent();
  void logHeadlessViewArea();
  QPointer<QWidget> m_headlessParent;
  QRect m_headlessArea;
  // What an object displays, for naming its picks.
  struct PickInfo {
    SelectionItem item;                    // complete, except for bodies
    std::shared_ptr<geometry::Shape> body; // bodies: names sub-shapes
    bool highlight = false;
    // The curve types of the body's edges as nameOwner found them, by the
    // edges' own shapes (the object's shape keeps them alive): whether a
    // spline is a line or a circle takes a fit, and each pick near the edge
    // asked it again (mitcad#6083).
    mutable std::unordered_map<const void*, QString> curveTypes{};
    // A body see-through by its appearance alone (mitcad#8199): picked as an
    // opaque one, its faces hiding what is behind them from a click.
    bool clearLook = false;
  };
  class Filter;
  // A shown body's faces for looking along a line (occluded()), made when
  // first needed.
  struct Occluder;

  struct BodyEntry {
    std::string uid;
    std::string component;
    int componentColor = -1;
    std::string occurrence;
    occ::handle<AIS_Shape> object;
    std::shared_ptr<geometry::Shape> shape;
    BodyDisplay::Style style;
    TopLoc_Location placement;
    QColor color;
    Appearance appearance;
    std::vector<BodyDisplay::FaceLook> faceLooks;
    // BodyDisplay::grain.
    std::optional<std::array<double, 3>> grain;
    // A normal body drawn as a ghost by setGhosts() (`style` is Ghost).
    bool ghosted = false;
    // Outside the active component (setActiveScope): a normal body is drawn
    // as a ghost that stays pickable (`style` stays Normal).
    bool inactive = false;
    // BodyDisplay::transparent.
    bool transparent = false;
    // BodyDisplay::sectioned and uncut.
    bool sectioned = false;
    std::shared_ptr<geometry::Shape> uncut;
    // BodyDisplay::tone.
    int tone = 0;
    // BodyDisplay::fade.
    double fade = 0.0;
    // BodyDisplay::nestCopy (mitcad#3698).
    std::string nestCopy;
    // BodyDisplay::sketchBackdrop (mitcad#3839).
    bool sketchBackdrop = false;
    // BodyDisplay::flat.
    bool flat = false;
    // The hidden-edge styles' edges: dashed through faces, solid in sight.
    occ::handle<AIS_Shape> hiddenEdges;
    occ::handle<AIS_Shape> visibleEdges;
    // Detached copies of its edges, which its lines and those of its
    // highlights and hover are drawn from (mitcad#1633): made when it is
    // shown with a shape they are not of, dropped with it.
    std::shared_ptr<const ViewEdges> edges;
    // A mesh body's display copy with its sharp edges kept (mitcad#2795,
    // view/MeshShading.hpp): made when it is shown with a shape it is not
    // of, dropped with it.
    std::shared_ptr<const MeshShading> meshShading;
    // Its faces placed, for occluded() (mitcad#217).
    mutable std::shared_ptr<Occluder> occluder;
    // Drawn as one of the instanced copies of its body (mitcad#3742): the
    // key of its InstanceSet in m_instanceSets (instanceLook()). Its
    // objects are then the set's copies (view/InstancedCopies.hpp), null
    // until showInstancedCopies() adds it. Empty for a body drawn by
    // objects of its own.
    std::string instanceLook;
    // How long showBody took to draw it (ms): a slow one is set aside when
    // it leaves the view (parkOrRemoveBody, mitcad#5397).
    double drawMs = 0.0;
  };

  // The instanced copies of one body in one look (mitcad#3742,
  // view/InstancedCopies.hpp): the shared objects whose presentations
  // every copy draws (the body's, and its edges' in the hidden-edge
  // styles), made once as showBody makes a body's own, and the one set
  // object of each that the context displays.
  struct InstanceSet {
    occ::handle<AIS_Shape> body;
    occ::handle<AIS_Shape> hiddenEdges;
    occ::handle<AIS_Shape> visibleEdges;
    occ::handle<AIS_InteractiveObject> bodySet;
    occ::handle<AIS_InteractiveObject> hiddenSet;
    occ::handle<AIS_InteractiveObject> visibleSet;
    // The shared objects' edges and mesh copy, the copies' entries take.
    std::shared_ptr<const ViewEdges> edges;
    std::shared_ptr<const MeshShading> meshShading;
    int displayMode = 1; // AIS_Shaded
    std::size_t copies = 0;
  };

  Aspect_Drawable occtDrawable();
  NCollection_Vec2<int> toDevicePixels(const QPointF& point) const;
  // An orbit past the edge of the screen (view/OrbitWrap.hpp).
  void wrapOrbitCursor(const QMouseEvent* event);
  void resetOrbitWrap();
  QPointF orbitPosition(const QMouseEvent* event);
  // A cube drag's hidden pointer (mitcad#4234): hidden once the drag goes
  // further than a click, shown again at the release (put back where the
  // press was), when the system refuses or puts back a jump, or when the
  // drag is cut off.
  void hideCubeDragPointer(const QMouseEvent* event, const QPointF& at);
  void showCubeDragPointer(bool putBack);
  Aspect_VKeyMouse viewButtons(Qt::MouseButtons buttons) const;
  Aspect_VKeyFlags viewFlags(Qt::KeyboardModifiers modifiers) const;
  // The keys that decide a press on the view (mitcad#1571): those of the
  // press that put the first button down, while a button is held; the keys
  // held now otherwise.
  Qt::KeyboardModifiers pressKeys(Qt::KeyboardModifiers live) const { return m_buttonKeys.value_or(live); }
  // Whether a press, a drag, a held F4 or a scroll's drag is under way:
  // what a window losing the activation ends (mitcad#1573).
  bool pointerInteractionHeld() const;
  // The view's window lost the activation, or the application did: end the
  // interaction unless the window now active is the same one or one of its
  // floating panels (mitcad#1573).
  void deactivated(const QWidget* active);
  void display(const occ::handle<AIS_Shape>& object, int displayMode, PickInfo info,
               bool pickable);
  // Shows a body in the visual style; the entry's objects are made here.
  // A copy of a component's body that can be drawn instanced
  // (instanceLook()) is left to showInstancedCopies() (mitcad#3742).
  void showBody(BodyEntry& entry);
  // showBody's drawing: with `shared`, the entry's objects are made in its
  // look as the shared objects of an instanced set (not placed, not
  // displayed, no picks); else as its own objects, displayed.
  void drawBody(BodyEntry& entry, bool shared = false);
  // The key of the instanced set a body is drawn in (mitcad#3742): its
  // shape and its look; empty when it is drawn by objects of its own (not
  // an occurrence's, or a look of its own: a ghost, inactive, transparent,
  // faded, sectioned, a preview, translucent, textured, a nest's copy).
  std::string instanceLook(const BodyEntry& entry) const;
  // The bodies showBody left to it, drawn: each joins its look's set; a
  // look without a set yet gets one when kInstancedCopies or more copies
  // have it, and its copies are drawn by objects of their own otherwise.
  // Sets left without copies are taken away. Called by every change that
  // shows bodies, before anything reads their objects.
  void showInstancedCopies();
  // Takes an instanced copy out of its set (removeBody); the set goes when
  // it has no copy left.
  void removeInstancedCopy(BodyEntry& entry);
  void removeInstanceSet(InstanceSet& set);
  // For the UI tests (mitcad#3742): the objects drawn for the bodies.
  void logInstancedCopies();
  // A shape (of the model's or the view's) drawn with the view's lines
  // (mitcad#1633, view/ViewEdges.hpp): its edges from detached copies, the
  // shown bodies' own where they have the edge (`first` tried first), so
  // that a highlight lies on the line it highlights; a shape without edges
  // as a plain AIS_Shape. Edges with `pieces` (edgesAsCut) are drawn as
  // those.
  occ::handle<AIS_Shape> fineShape(const TopoDS_Shape& shape, const ViewEdges* first = nullptr,
                                   const std::vector<ViewEdgePieces>* pieces = nullptr) const;
  // How many faces of `shape` (a highlight's, the hover's chain) the view
  // may not mesh (mitcad#4562, unmeshableHighlightFaces): faces a job left
  // without a triangulation when it meshed their body for display, of the
  // shown bodies, `body` and the bodies the view showed before
  // (m_leftBodies, mitcad#4652: a hidden body's faces in the timeline's
  // hover).
  std::size_t unmeshableFaces(const TopoDS_Shape& shape, const geometry::Shape* body = nullptr) const;
  // The shown body that a piece of a thing taken away is of or, for a mount's
  // joint, lies over; null when none is shown there.
  const BodyEntry* bodyTakenFrom(const SelectionItem& thing, const TopoDS_Shape& piece) const;
  // The shown body's copies for a body shape, null when none.
  const ViewEdges* bodyEdges(const geometry::Shape* body) const;
  // A body shown elsewhere (mitcad#838): its objects take the placement,
  // drawn from what they have (no presentation computed again).
  void placeBody(BodyEntry& entry, const TopLoc_Location& placement);
  void removeBody(BodyEntry& entry);
  // Bodies set aside instead of removed (mitcad#5397): a body that leaves
  // the view in a change of setBodies and was slow to draw keeps its
  // objects, erased from the view with their presentations and picks
  // computed, so that the same shape coming back in the same look (a
  // feature's edit: its body at the end of the timeline, rolled back, its
  // preview with the same result, and at the end again) is shown from them
  // instead of being drawn anew from its faces. A set-aside body goes after
  // kParkedChanges changes of the bodies, when more than kParkedBodies are
  // set aside (the quickest to draw first), and when the view's look they
  // were drawn in changes (a style, color or mesh change of the view
  // drops them). A body drawn anew for its own state (a ghost, an inactive
  // one) keeps them (mitcad#5492): that state is the body's, which
  // setBodies compares when the shape comes back. A body drawn anew takes
  // the copies of the edges it shares with them (ViewEdges).
  struct ParkedLook {
    VisualStyle style = VisualStyle::ShadedVisibleEdges;
    QColor paper;
    bool componentColors = false;
    bool backgroundDark = false;
    double transparentLevel = 0.0;
    bool cullSeeThrough = true;
    HiddenEdgeStyle hiddenEdgeStyle = HiddenEdgeStyle::NormalDashes;
    Quantity_Color edgeColor;
    double edgeWidth = 0.0;
    bool ignoreAppearances = false; // BodyEdgeLook::ignoreAppearances (mitcad#5819)
    bool clearLook = false;         // a clear look drawn see-through (mitcad#8199)
    bool operator==(const ParkedLook& other) const;
  };
  struct ParkedBody {
    std::string key; // setBodies' key of the body
    BodyEntry entry;
    ParkedLook look;
    std::uint64_t change = 0; // m_bodyChanges when it was set aside
  };
  ParkedLook parkedLook(const BodyEntry& entry) const;
  // Sets the body aside when it qualifies, else removes it (removeBody).
  void parkOrRemoveBody(const std::string& key, BodyEntry& entry);
  // Shows a set-aside body again from its objects.
  void unparkBody(BodyEntry& entry);
  // Removes the set-aside bodies (all, or those over the limits); `why`
  // for the log.
  void dropParkedBodies(const QString& why);
  void trimParkedBodies();
  // For the UI tests (mitcad#5492): why none of the bodies set aside with
  // `key` could show `body`, which is drawn anew.
  void logParkedMisses(const std::string& key, const BodyDisplay& body, BodyDisplay::Style style, bool inactive);
  // Each shown sketch entity with what the maps by object hold of it (null:
  // nothing), in m_sketchEntities' order: looked up once, on all cores, for
  // the passes over all of them that a refresh ends with (mitcad#6489; the
  // regions' outlines and each log line looked a dense drawing's 50 192
  // entities up again, one by one). Good until an entity, a copy or a pick
  // is added or taken away.
  struct SketchEntityLook;
  struct ShownSketchEntity {
    const occ::handle<AIS_Shape>* object = nullptr;
    const SketchEntityLook* look = nullptr;
    const PickInfo* info = nullptr;
    const occ::handle<AIS_Shape>* through = nullptr; // its copy through the bodies
  };
  using ShownSketchEntities = std::vector<ShownSketchEntity>;
  ShownSketchEntities shownSketchEntities() const;
  // Whether setGhosts() covers an occurrence's own bodies (ghostCovers).
  bool isGhosted(const QString& occurrence) const;
  // Inactive ghosts (setActiveScope, mitcad#420): whether what an occurrence
  // places lies outside the active component, and whether an item (a
  // sketch entity, profile or datum) is drawn as one.
  bool isInactive(const QString& occurrence) const;
  bool isInactiveItem(const SelectionItem& item) const;
  // The same by the scope alone, whatever the setting (the pick priority).
  bool outsideActive(const QString& occurrence) const;
  bool outsideActive(const SelectionItem& item) const;
  // Whether what lies outside the scope is drawn as ghosts: the setting,
  // or always for Edit in Place's assembly (`outside`, mitcad#2353).
  bool ghostsShown() const;
  // Draws the bodies, sketch entities, profiles and datums by the scope
  // and the setting again; `faded` restyles the pale ones too (their
  // colour follows the background).
  void applyInactiveGhosts(bool faded = false);
  // Marks an object as drawn pale or not; true when that changed.
  bool markInactive(const occ::handle<AIS_Shape>& object, bool inactive);
  bool drawnInactive(const occ::handle<AIS_Shape>& object) const {
    return m_inactiveObjects.count(object.get()) != 0;
  }
  // A profile's and a datum's look, pale when drawnInactive(); a datum's
  // display mode.
  void styleProfile(const occ::handle<AIS_Shape>& profile) const;
  // A profile in the layer, and with the hover, that setProfilesFirst()
  // gives it now; the layer of a profile's selection highlight.
  void placeProfile(const occ::handle<AIS_Shape>& profile);
  Graphic3d_ZLayerId profileHighlightLayer() const;
  // The hover styles of the regions (m_profileHover in the regions' layer,
  // m_profileSightHover in the top layer) in `color`, their fill no more
  // opaque than the regions' (ProfileFillLook::hoverTransparency,
  // mitcad#4496).
  void styleProfileHovers(const QColor& color);
  // Logs "View profile fill: color #202020, opacity 10 %; drawn: 1 of 1
  // filled regions, 1 unfilled; hover fill opacity 10 %, outline #e040e0"
  // when it changed (mitcad#4496): the regions drawn in the look's colour
  // and transparency read back from their aspects, and the hover's fill
  // and outline from its style.
  void logProfileFill();
  // The regions' outlines without the edges a shown curve of their sketch
  // lies on (mitcad#5779, GitHub mitcad/Mitcad#1817): there the curve draws
  // its own stroke, in its own colour and width, and the region's blue
  // outline at the same depth no longer shows through it in stretches as
  // the view turns. An edge no shown curve draws (a construction or centre
  // line has no region; a curve not shown) keeps its outline, and while an
  // input takes profiles (setProfilesFirst) every outline is whole, as the
  // regions are then drawn through the bodies that hide their curves. The
  // hover draws the whole outline (ProfileShape::kWholeOutlineMode).
  // `profiles` with their sketch's uid; those whose outline changed drawn
  // again when `redisplay`, their picks kept (mitcad#5495). `shown`: the
  // shown entities when the caller has looked them up (as in the logs
  // below, mitcad#6489); else looked up here.
  void coverProfileOutlines(const std::vector<std::pair<occ::handle<AIS_Shape>, QString>>& profiles,
                            bool redisplay, const ShownSketchEntities* shown = nullptr);
  // The same for the shown profiles of `sketches` (every one when null),
  // then logged.
  void coverProfileOutlinesOf(const std::set<QString>* sketches, const ShownSketchEntities* shown = nullptr);
  // What setProfilesFirst(false) left for the next frame (m_profilesUnsettled).
  void settleProfiles();
  // Logs "View profile outlines: 5 regions, 12 of 13 edges drawn by their
  // curves" when it changed (", whole while regions are on offer" during
  // setProfilesFirst).
  void logProfileOutlines();
  QString m_loggedProfileOutlines;
  // `owner`: the datum's uid; an origin axis takes its axis' colour in the Corner
  // style (setOriginLook, mitcad#1748).
  int styleDatum(const occ::handle<AIS_Shape>& object, SelectKind kind, const QString& owner = QString()) const;
  // setInputHoverColor (mitcad#3180): the hover's colour over an object of
  // its own colour (the hover's own colour without one); each datum's and
  // sketch curve's hover style for it, after their looks change; the
  // hover's style of a colour put in the hover's place.
  QColor hoverColorOver(const occ::handle<AIS_InteractiveObject>& object) const;
  // setHoverColor's and setInputHoverColor's styles in `color`.
  void applyHoverColor(const QColor& color);
  void updateReadableHovers();
  const occ::handle<Prs3d_Drawer>& readableHoverStyle(const QColor& color);
  // Logs "Command hover: …" for the object under the mouse
  // (setInputHoverColor).
  void logCommandHover();
  void logInactiveGhosts();
  // Whether a picked item is a transparent body's (BodyDisplay::transparent),
  // or one of its faces, edges or vertices, or their highlight.
  bool isTransparentPick(const SelectionItem& item) const;
  // Logs "View transparent: <n> bodies" or "View transparent: none" when
  // that changes.
  void logTransparent();
  // Whether the body is drawn as a faint see-through surface (a transparent
  // normal body, not inactive, in a shaded style; showBody).
  bool drawnSeeThrough(const BodyEntry& entry) const;
  // Whether a sketch being edited fades the body (mitcad#3236) as it is
  // drawn now.
  bool drawnFaded(const BodyEntry& entry) const;
  // The color a body is drawn in: its appearance's, or its component's
  // with Component Colors on; invalid for the default body color. How
  // see-through a design's body is drawn (0: opaque): by its display state
  // (transparent, faded, a ghost: stateTransparency) and by its appearance
  // (glass, mitcad#8199), the more see-through of the two.
  QColor lookColor(const BodyEntry& entry) const;
  double lookTransparency(const BodyEntry& entry) const;
  double stateTransparency(const BodyEntry& entry) const;
  // Whether clear appearances are drawn see-through now (mitcad#8199): in the
  // shaded styles, not in the component palette's colors, nor under a rendered
  // image, which needs the bodies' depth to hide what lies behind them.
  bool clearLooksDrawn() const;
  // How see-through an appearance is drawn now (0: opaque).
  double drawnClear(const Appearance& appearance) const;
  // Whether the body is drawn see-through by its own appearance alone: a
  // normal body, not inactive, transparent, faded or Translucent.
  bool drawnClearAlone(const BodyEntry& entry) const;
  // What names the picks of the object that draws a body, for every way it
  // comes to be shown: drawn (drawBody), as an instanced copy
  // (showInstancedCopies), or again from its set-aside objects (unparkBody).
  PickInfo bodyPickInfo(const BodyEntry& entry) const;
  // Whether the body's appearance or one of its faces' is clear.
  static bool hasClearLook(const BodyEntry& entry);
  // Whether the body is of the assembly around a design edited in place
  // (ActiveScope::context).
  bool inContext(const BodyEntry& entry) const;
  // Where the object that draws a body (an instanced copy's: its set's) is
  // in another look than the body asks for: its color, how see-through it
  // is, its painted faces' colors, and the color of the faces its
  // presentation draws (mitcad#6848). In words for the log ("drawn #b0b0b0,
  // not #cc3333"); empty when it is as asked, for previews and tools, and
  // in the wireframe styles, which draw no faces' colors.
  QString drawnLookFault(const BodyEntry& entry) const;
  // poseBodies' later frames: places these bodies where they are drawn.
  // False, with nothing done, when one of them is not drawn as it was.
  bool placeShownBodies(const BodyPoses& base, const BodyPoses::Moved& moved, const BodyPoses::Moved& places,
                        BodiesUpdate update);
  static std::string bodyKey(const BodyDisplay& body);
  // Tells that bodies were shown, changed or placed elsewhere.
  void announceBodies(BodiesUpdate update);
  PoseShown<BodyDisplay> m_poseShown;
  std::uint64_t m_bodyLists = 0; // the lists setBodies() was given
  // What can hide the design's bodies' looks while their objects are in
  // them (mitcad#6924): a command's preview, a component being placed, the
  // selection's highlights, a body highlighted whole, and a presentation
  // not updated since its object changed. In words for the log; "none"
  // without any.
  QString drawnOver() const;
  // Logs "View transparent faces: <n> bodies at <p>%" (the levels of the
  // bodies drawn see-through as their presentations have them) or "View
  // transparent faces: none" when that changes (mitcad#3250).
  void logSeeThrough();
  // Whether the body is one the Translucent style draws (mitcad#3256): a
  // normal body, not inactive (that one is drawn so in every style).
  bool drawnTranslucent(const BodyEntry& entry) const;
  // Logs "View translucent: <n> bodies at <p>%" (the levels as the
  // presentations have them) or "View translucent: none" when that changes
  // (mitcad#3256); called by logSeeThrough().
  void logTranslucent();
  // Logs "View faded:<n> bodies at <p>%" or "View faded: none" when that
  // changes (BodyDisplay::fade, mitcad#3236).
  void logFaded();
  // The rendered mode's layer for a body, and its edges hidden under a
  // rendered image.
  void applyRenderedVisibility(BodyEntry& entry);
  // A snapshot of `size` (mitcad#4886, GitHub mitcad/Mitcad#1654): the
  // rendered image is of the view's camera and aspect when it was set; for
  // a picture of another camera or aspect it is taken out (the bodies drawn
  // with their edges, as under no image) rather than stretched over it, and
  // put back after. Returns whether it was taken out, and why in `why`.
  bool takeOutRenderedImage(const QSize& size, QString& why);
  void putBackRenderedImage();
  // The background colours again (after a rendered image).
  void applyBackground();
  void bindGestures();
  // Starts a smooth camera move to `end` (or jumps when not animating).
  void moveCamera(const occ::handle<Graphic3d_Camera>& end);
  // showForPick's framing (mitcad#7326) while a panel that opens or a new
  // size of the view may still move it: until the view and the panels have
  // settled (settlePickFraming), a press in the view or another camera move.
  struct PickFraming {
    gp_Dir toCamera;
    gp_Dir up;
    Bnd_Box box;
    double share = 0.0;
  };
  bool framePick(const PickFraming& framing);
  void followPickFraming();
  void settlePickFraming();
  std::optional<PickFraming> m_pickFraming;
  QTimer* m_pickSettleTimer = nullptr; // made by the first showForPick
  QElapsedTimer m_pickSettleClock;     // since it was started
  // Where the last glide of showForPick or returnFromPick ends; it runs
  // while the view's animation goes there.
  occ::handle<Graphic3d_Camera> m_pickGlideEnd;
  // The left press or its release fell in such a glide: its click picks
  // nothing (OnSelectionChanged).
  bool m_clickInPickGlide = false;
  // The glide into a sketch (lookAtSketchPlane, mitcad#4293): noted once
  // moveCamera started it, its clock restarted at its first frame and its
  // frames between the views counted (stepSketchGlide, before and after
  // OCCT moves the camera in a frame), its end logged once
  // (finishSketchGlide: "ended", "ended at its end", "taken over by
  // another camera move", ...).
  void startSketchGlide();
  // The turn of lookAtSketchPlane once the camera is saved: entering a
  // sketch (`saveCamera`: its origin or face kept in view) or Look At.
  void turnToSketchPlane(bool saveCamera, const TopoDS_Shape& face);
  void stepSketchGlide(bool beforeFrame);
  void finishSketchGlide(const QString& how);
  bool m_sketchGlide = false;
  bool m_sketchGlideClockPending = false;
  int m_sketchGlideBetween = 0;
  // Its play speed: 1, or for UI tests MITCAD_TEST_SKETCH_GLIDE_PERCENT
  // over 100.
  double m_sketchGlideSpeed = 1.0;
  void fitCamera(const occ::handle<Graphic3d_Camera>& camera) const;
  // The group a fit frames in place of everything shown, where `whole`, the
  // camera of everything, would draw it too small to see.
  std::optional<Bnd_Box> groupToFrame(const Graphic3d_Camera& whole) const;
  // Fits `box`, everything shown, or the group in place of it
  // (groupToFrame); false when the box has no size.
  bool fitShown(const occ::handle<Graphic3d_Camera>& fitted, const Bnd_Box& box, double margin) const;
  // Takes the groups for the depth range (BodyStencilView::ZFitAllBounds).
  void updateViewGroups();
  // The layers drawn about the group the view looks at when it is far away,
  // else about the origin; true when that changed.
  bool followViewGroup();
  // The origin planes' box (m_originBox) in the camera's direction, at a
  // visible height that does not depend on the view's size or the cards
  // (mitcad#1000), moved to the middle of the free area.
  void frameOrigin(const occ::handle<Graphic3d_Camera>& camera) const;
  // "View: new design looks along …" (frameNewDesign, mitcad#1683).
  void logNewDesignLook() const;
  // The pending fit (m_fitPending) on a camera: a new design's framing or
  // fitCamera; and made on the view's camera, as the next frame does.
  void fitPending(const occ::handle<Graphic3d_Camera>& camera) const;
  void applyPendingFit();
  // The model height the view shows at the target, mm (the camera's
  // ViewDimensions().Y(); OCCT's scale only in a view wider than tall).
  double visibleHeight() const;
  // turnTo's and turnToFace's work, which runViewOperation guards: fitted,
  // or at the height the view shows at the target (`keepZoom`).
  void turnCameraTo(const gp_Dir& direction, const gp_Dir& up, bool keepZoom);
  // Frames the end camera of a turn the orientation cube starts
  // (setViewCubeFit, mitcad#2684): with Keep zoom on cube turns and face
  // views a face's, an edge's or a corner's (mitcad#3096) turned about the
  // view's target at the height it shows there, as turnToFace; else fitted
  // to what AIS_ViewCube fits (the selection's
  // box when it fits the selection, else the shown objects') with its
  // margin, in the projection Perspective with Orthographic Faces gives it,
  // and into the part of the view the panels leave free (fitToFreeArea).
  // True: the camera is framed.
  bool fitCubeTurn(const occ::handle<Graphic3d_Camera>& end) const;
  // Runs a camera change that a button, a command or a slot starts
  // (mitcad#773): an exception out of a Qt slot ends the application, so a
  // failure (OCCT's or a standard one) is logged instead, "View operation
  // failed: <operation> (<step>): <type>: <message>", and the camera is put
  // back as it was. The step is the last m_viewStep the operation set.
  // True when it ran without a failure.
  bool runViewOperation(const QString& operation, const std::function<void()>& run);
  // setCamera's work: the camera for `state`, moved to smoothly (`glide`,
  // when the navigation settings say so) or at once. False when the state
  // makes no view (an eye on its target, no height) or the change failed.
  bool placeCamera(const CameraState& state, bool glide);
  // A camera animation still running ends now, at its end (settleCamera,
  // fitAll: a fit made while it runs would be undone by its next steps).
  void endCameraGlide();
  // The part of the view the floating cards leave free (the whole view when
  // there are no cards).
  QRectF freeArea() const;
  // Zooms out and pans a camera that has been fitted to the whole view so
  // that the fitted objects are inside freeArea() and centred in it.
  void fitToFreeArea(const occ::handle<Graphic3d_Camera>& camera) const;
  // The camera move that brings what the middle of the view shows (at the
  // depth of the camera's centre) to the middle of freeArea(), without a
  // zoom; none while the view has no size.
  gp_Vec freeAreaShift(const occ::handle<Graphic3d_Camera>& camera) const;
  // The view's camera zoomed by `factor` (2: twice as large) about what the
  // middle of freeArea() shows (zoomFitted, zoomToVisibleHeight), as the
  // view operation `operation`.
  void zoomAboutFreeMiddle(double factor, const QString& operation);
  // fitToFreeArea and freeAreaShift for another part of the view.
  void fitToArea(const occ::handle<Graphic3d_Camera>& camera, const QRectF& area) const;
  gp_Vec areaShift(const occ::handle<Graphic3d_Camera>& camera, const QRectF& area) const;
  // Where a box (model coordinates) is on the view: its corners' bounds.
  QRectF screenBox(const Bnd_Box& box) const;
  QRectF cubeArea() const;
  // A copy of the camera moved so that what the view shows moves `shift`
  // pixels on the screen (its direction and zoom kept); null without
  // screen axes to move along (mitcad#773).
  occ::handle<Graphic3d_Camera> pannedCamera(const QPointF& shift) const;
  void placeHomeButton();
  // A length of the cube's corner at 100 % at the cube's size: a place
  // rounded half away from zero, a button's or an icon's size rounded down,
  // so that buttons side by side at 100 % never overlap (mitcad#2071).
  int cubeScaled(int length) const;
  int cubeScaledSize(int length) const;
  // The home button's and the arrows' sizes and icons at the cube's size,
  // and "Orientation cube corner …" when the measures change.
  void sizeCubeButtons();
  void logCubeCorner();
  // "Orientation cube axes clear of the cards" or "Orientation cube axes
  // under a card: X, Z" (mitcad#5669, for UI tests) when it changes: the
  // axis triad's letters (cubeAxisLetterBoxes) against the cards over the
  // view (setCoveredRects), after a layout, a move of the cube's corner and
  // a camera that came to rest in another direction.
  void logCubeAxes();
  // The buttons over the view take dark or light icons by the background.
  void updateOverlayIcons();
  // What a shown sketch entity's colour and line follow (setSketchEntities):
  // fully constrained geometry and centre lines are light on a dark
  // background (mitcad#253).
  struct SketchEntityLook {
    bool point = false;
    bool construction = false;
    bool centerline = false;
    bool constrained = false;
    bool reference = false;
    bool temporary = false; // shown only for a command (mitcad#546)
    bool hidden = false;    // a point without its marker (Show points off, mitcad#1705)
    bool darkFace = false;  // its sketch lies on a dark face (mitcad#2034)
    bool centre = false;    // a curve's centre: keeps its marker with Show points off (mitcad#3669)
    bool lone = false;      // on no curve: a cross with Show points off (mitcad#3669)
    bool crossed = false;   // drawn as that cross now (Show points off, mitcad#3669)
    bool previewed = false; // a command's preview made it: neither constrained nor projected here (mitcad#6690)
    bool operator==(const SketchEntityLook& other) const {
      return point == other.point && construction == other.construction && centerline == other.centerline &&
             constrained == other.constrained && reference == other.reference && temporary == other.temporary &&
             hidden == other.hidden && darkFace == other.darkFace && centre == other.centre && lone == other.lone &&
             crossed == other.crossed && previewed == other.previewed;
    }
  };
  void styleSketchEntity(const occ::handle<AIS_Shape>& object, const SketchEntityLook& look) const;
  // A shown sketch entity computed again after a change of its style or its
  // dashes: its highlights' presentation and its picks (the context's
  // Redisplay), and what its batch draws of it. It has no presentation of
  // its own whose computation would tell the batch (mitcad#5495).
  void redisplaySketchEntity(const occ::handle<AIS_Shape>& object);
  // A shown curve's colour: its kind's, pale outside the active component,
  // lighter when shown only for a command.
  Quantity_Color sketchCurveColor(const occ::handle<AIS_Shape>& object, const SketchEntityLook& look) const;
  // A shown point's marker image as styleSketchEntity draws it, and the key
  // it is shared under (`key`); with `draw` false only the key, and a null
  // image (mitcad#4966: an image shared under its key is drawn once, not
  // once per point of a drawing's tens of thousands).
  QImage sketchPointMarker(const occ::handle<AIS_Shape>& object, const SketchEntityLook& look, QString& key,
                           bool draw = true) const;
  // The point's marker image under its key (`suffix` appended), drawn and
  // made faint (`through`, styleSketchThrough) only when no image has that
  // key yet (mitcad#4966).
  // `ratio`: the device pixel ratio when the caller has read it already
  // (mitcad#5910: setSketchEntities reads it once, not once per point and
  // per point's copy through the bodies); 0 reads it here.
  occ::handle<Graphic3d_MarkerImage> sketchPointImage(const occ::handle<AIS_Shape>& object,
                                                      const SketchEntityLook& look, bool through,
                                                      double ratio = 0.0) const;
  // The images sketchPointImage found, by what decides them (mitcad#5335):
  // the point's state and look flags, the paper's color and the device
  // pixel ratio. The key's text (two color names and a number) was made
  // for each point of a dense drawing at every refresh and restyle.
  occ::handle<Graphic3d_MarkerImage> sketchPointImageOf(const occ::handle<AIS_Shape>& object,
                                                        const SketchEntityLook& look, bool through) const;
  using SketchPointImageKey = std::tuple<int, unsigned int, double>;
  mutable std::map<SketchPointImageKey, occ::handle<Graphic3d_MarkerImage>> m_sketchPointImages;
  // Whether the entity is drawn over a halo (mitcad#302): fully constrained
  // curves and centre lines, whose colour follows the background and would
  // otherwise vanish over a body's face of the same tone. On a dark
  // background always (a light line over the light default body); on a
  // light one only over a dark face (mitcad#2034: over the default body
  // the dark line has contrast enough, and the halo only made a fringe).
  bool hasSketchHalo(const SketchEntityLook& look) const;
  // Whether the entity takes the custom style of fully constrained curves
  // (setConstrainedCurveLook, mitcad#3201): a fully constrained curve, not
  // construction or projected geometry, while the style is on.
  bool customConstrainedStroke(const SketchEntityLook& look) const;
  // A sketch curve's line width in device pixels: the custom style's for
  // those that take it, Projected line width's for a projected curve
  // (mitcad#4536), else `plain` (logical pixels), times the ratio.
  double sketchCurveWidth(const SketchEntityLook& look, double plain) const;
  // Whether the entity takes Projected line width (setProjectedLineWidth,
  // mitcad#4536): a projected curve, not a point.
  static bool projectedStroke(const SketchEntityLook& look);
  // Projected line width in device pixels (the logical width times the
  // ratio).
  double projectedStrokeWidth() const;
  // The look of the shown sketch entity a selection item names (as
  // sketchCurveLineType finds it), or none.
  const SketchEntityLook* shownSketchEntityLook(const SelectionItem& item) const;
  // The width of a sketch curve's selection highlight in device pixels:
  // the Selected line width's, and never narrower than a projected curve
  // it lies on (mitcad#4536).
  double sketchCurveHighlightWidth(const SelectionItem& item) const;
  // The hover style of a projected curve drawn wider than the hover's
  // lines (mitcad#4536): as the view's hover (or a readable one's) in
  // `color`, as wide as the curve; restyled at each call.
  const occ::handle<Prs3d_Drawer>& projectedHoverStyle(const QColor& color);
  // Logs "Sketch projected curves: line width thick; 3 curves 4 px (4 x
  // ratio 1), 3 through 4 px; highlight 4 px" (the first curve's and
  // copy's line as OCCT draws it, the width of a highlight over one) or
  // "line width thin; none" when it changed (for UI tests, mitcad#4536).
  // `projected`: the shown projected curves when the caller has found them
  // already (mitcad#5495: a dense drawing's 50 192 entities gone through
  // once, not twice); nothing finds them here.
  void logProjectedCurves(const std::vector<occ::handle<AIS_Shape>>* projected = nullptr);
  // Logs "Sketch constrained curves: custom, color #209a48, line width
  // normal; 4 curves 3 px (3 x ratio 1) in #209a48, 0 outlined, 4 through
  // 3 px in #209a48" (the first curve's and copy's line as OCCT draws it)
  // or "automatic (...); 4 curves 2 px (2 x ratio 1), 3 outlined" when it
  // changed (for UI tests).
  void logConstrainedCurves(const ShownSketchEntities* shown = nullptr);
  // The halo: a wider line in the background's tone under the entity's.
  void styleSketchHalo(const occ::handle<AIS_Shape>& halo, const SketchEntityLook& look) const;
  // Gives the shown entity its halo, restyles it or takes it away, as
  // hasSketchHalo says now (the background or the face changed).
  void updateSketchHalo(const occ::handle<AIS_Shape>& object, const SketchEntityLook& look);
  // The line type of a sketch curve's selection highlight: the curve's own
  // (mitcad#1619), dashed for construction geometry, dash-dot for a centre
  // line, else (and for a curve not shown) solid.
  Aspect_TypeOfLine sketchCurveLineType(const SelectionItem& item) const;
  // Those of the sketch curves' highlights among `highlights`, in order.
  std::vector<Aspect_TypeOfLine> sketchHighlightLines(const std::vector<HighlightDisplay>& highlights) const;
  // Draws the shown highlights again when a sketch curve under one changed
  // its line type (Construction, Centerline; mitcad#1619).
  void refreshSketchHighlightLines();
  // Logs "Sketch entities of the preview: 1 curves in #266ee8, 0
  // construction, 1 points", what a command's applied preview made of the
  // sketches (SketchEntityDisplay::previewed), or "none", when it changed
  // (for UI tests, mitcad#6690).
  void logPreviewedSketchEntities(const std::vector<SketchEntityDisplay>& entities);
  QString m_loggedPreviewedSketch = QStringLiteral("none");
  // Logs "Sketch halos: <n> dark|light" when it changed (for UI tests).
  void logSketchHalos(const ShownSketchEntities* shown = nullptr);
  // Logs "Sketch layers: halos < curves and highlights < points and point
  // highlights; …" when it changed: the order the sketch layers are drawn
  // in, read from the viewer (for UI tests, mitcad#897).
  void logSketchLayers();
  // Logs "Sketch point markers: <n> drawn, <m> hidden" when it changed (for
  // UI tests, mitcad#1705).
  void logSketchPointMarkers(const ShownSketchEntities* shown = nullptr);
  // Whether a shown sketch entity is a point drawn without its marker
  // (setSketchPointsHidden): a point on a curve, not a centre (mitcad#3669)
  // unless setSketchCentresShown(false) (mitcad#4705).
  bool sketchPointHidden(const SketchEntityLook& look) const;
  // Whether it is a lone point drawn as a cross instead (mitcad#3669).
  bool sketchPointCrossed(const SketchEntityLook& look) const;
  // Adds a shown point to the counts as it is drawn.
  void countSketchPointMarker(const SketchEntityLook& look, SketchPointMarkers& markers) const;
  // Restyles the shown points after setSketchPointsHidden or
  // setSketchCentresShown changed, and logs the counts.
  void restyleSketchPointMarkers();
  // The faint copy drawn through the bodies of a shown entity of the
  // sketch setSketchThrough names (mitcad#1762): made, restyled or taken
  // away as the entity and the setting say. A point without its marker
  // (Show points off) has none.
  void updateSketchThrough(const occ::handle<AIS_Shape>& object, const SketchEntityLook& look);
  void removeSketchThrough(const AIS_InteractiveObject* object);
  // What a copy through the bodies is drawn with (mitcad#4966): a point's
  // faint marker image, or a curve's colour, width, pattern and the view's
  // dash period and line ratio. A copy whose style stayed keeps its
  // presentation: a refresh or the start of a sketch's edit no longer
  // computes the copies of a drawing's 50 000 entities again (and the view
  // no longer makes all their buffers again at its next frame).
  struct SketchThroughStyle {
    const Graphic3d_MarkerImage* image = nullptr;
    double red = 0.0;
    double green = 0.0;
    double blue = 0.0;
    double width = 0.0;
    int dash = 0;
    double period = 0.0;
    double ratio = 0.0;
    bool quads = false;
    bool operator==(const SketchThroughStyle& other) const {
      return image == other.image && red == other.red && green == other.green && blue == other.blue &&
             width == other.width && dash == other.dash && period == other.period && ratio == other.ratio &&
             quads == other.quads;
    }
  };
  SketchThroughStyle sketchThroughStyle(const occ::handle<AIS_Shape>& object, const SketchEntityLook& look) const;
  void styleSketchThrough(const occ::handle<AIS_Shape>& through, const occ::handle<AIS_Shape>& object,
                          const SketchEntityLook& look) const;
  // Logs "Sketch through the bodies: ..." when it changed (for UI tests),
  // and the fully constrained curves' lines with `constrainedCurves`
  // (setSketchEntities logs those once, with its halos: mitcad#5335).
  void logSketchThrough(bool constrainedCurves = true, const ShownSketchEntities* shown = nullptr);
  // Whether a shown entity of this sketch gets its faint copy: the edited
  // sketch's in sketch mode, every sketch's outside it while
  // setSketchesThroughBodies is on (mitcad#1931).
  bool sketchDrawnThrough(const QString& sketch) const;
  // A shown profile's faint copy through the bodies (mitcad#1931): made,
  // restyled or taken away as the settings say; all of them, those of
  // profiles no longer shown taken away.
  void updateProfileThrough(const ProfileKey& key, const occ::handle<AIS_Shape>& profile);
  void updateProfilesThrough();
  // Logs "Sketches through the bodies: ..." when it changed (for UI tests).
  void logSketchesThrough(const ShownSketchEntities* shown = nullptr);
  // Recolours the sketch entities shown after the background turned dark
  // or light.
  void restyleSketchEntities();
  // The sketches' curves, halos and copies through the bodies drawn again
  // at a new device pixel ratio (applyDevicePixelRatio, mitcad#2063).
  void restyleSketchLines();
  // The orientation cube and the pick tolerance are in device pixels; this
  // scales them by the widget's device pixel ratio (no change at 1).
  void applyDevicePixelRatio();
  // OCCT's own selection style in the selection look (mitcad#1803).
  void setOwnSelectionStyle();
  // The selection look or the ratio changed: OCCT's selection, the hover
  // and the highlights shown restyled, the look logged.
  void restyleHighlights();
  void logSelectionLook();
  // The line an edge's or a curve's highlight is drawn with, for the log
  // (setSelectionLook).
  void noteHighlightLine(SelectKind kind, const occ::handle<AIS_Shape>& object);
  // The fill and boundary lines (none when it draws none) a face's, a
  // feature's, a profile's, a plane's, a body's or a component's highlight
  // is drawn with, for the log (mitcad#4295).
  void noteHighlightFill(SelectKind kind, const Quantity_Color& fill, const std::optional<Quantity_Color>& boundary);
  // Sets the cube's size and place (device pixel ratio, insets) and shows it
  // again.
  void applyCubePlacement();
  // Only its place (cubeMiddle from its anchor corner, mitcad#3347): while
  // the corner is dragged, without showing it again.
  void applyCubePersistence();
  // Where applyCubePersistence puts the cube now: the anchor corner OCCT
  // keeps it at, the cube's middle in from there in widget pixels and the
  // device pixel ratio; and where it last put it (mitcad#6567).
  using CubeStand = std::tuple<CubeAnchor, QPoint, qreal>;
  CubeStand cubeStand() const;
  std::optional<CubeStand> m_cubeStand;
  // The orientation cube's arrows (P9): shown while the view looks
  // straight at a face; the triangles turn the view to the face beside it,
  // the curved arrows roll it 90 degrees about the line of sight.
  void placeCubeArrows();
  void updateCubeArrows();
  // With native controls: shownCubeArrows from the Qt arrows' places.
  void publishCubeArrows();
  void turnCube(const QString& arrow);
  // The user's navigation moved the camera: viewNavigated with the action's
  // name (mitcad#2369).
  void userNavigated(NavigationAction action);
  // Logs the camera, and with MITCAD_LOG_PICKS where the cube's faces,
  // edges and corners can be clicked, once the camera rests.
  void cameraMoved();
  void logCamera();
  // For UI tests (mitcad#1996): the camera restoreCamera put back, its
  // aspect against the view's size in device pixels and a circle at its
  // target as drawn ("View: camera restored, aspect a for a view of WxH
  // px (the view's aspect), a circle drawn X x Y px (round)"; "another
  // aspect" and "squashed" otherwise).
  void logRestoredCamera() const;
  void logOrientationCube();
  // Whether the cube is drawn in its own perspective (mitcad#774): always
  // in Perspective, never in Orthographic, and in Follow the View
  // (mitcad#2641) when the camera's mono projection is a perspective one.
  bool cubeInPerspective() const;
  // The cube's own perspective (mitcad#774) on or off as
  // cubeInPerspective gives, seen from where the camera looks from now: its
  // presentation and picking made again when either changed (true then).
  bool updateCubeEye();
  // The image references drawn far to near for the camera as it is now
  // (mitcad#8110, view/ImageReferenceView.cpp): made again when the order
  // changed (true then).
  bool orderImageReferences();
  // The cube's lit part as the frame just drew it, with
  // MITCAD_LOG_ORIENTATION_CUBE set, when it or the camera's direction
  // changed, for UI tests (mitcad#6567): "Orientation cube part lit: front,
  // 0.00 px off its part, looking 0 1 0 (perspective)".
  void logCubeHoverDrawn();
  // The orientation cube's box as drawn, in widget pixels: its corners
  // through its own perspective (if any) and its transform persistence as
  // the renderer applies it (mitcad#766: an orthographic cube is the same
  // in a perspective view as in an orthographic one). Empty before the view
  // has its window.
  QRectF cubeOutline() const;
  // Navigation (mitcad#214): the state evaluated now, and a step of input
  // without a release (wheel, pinch, roll, resize).
  void updateNavigation();
  void navigationStep();
  // A step of the user's input (not one made inside a frame, nor a resize):
  // its navigation starts with it, so that the step's own frame is timed in
  // it, also when that is its only one (mitcad#8048).
  void navigationInput();
  // Whether the hover's pick waits (mitcad#3481): while the camera is
  // navigated (a held button that orbits or pans, a wheel burst, a
  // trackpad's drag, a pointer move gesture, a camera animation), each
  // frame would pick what moves under a pointer that is not resting; not
  // for a button the view does not navigate with (sketch input's left
  // button, which its tools drag with) nor for View › Turntable's turn alone.
  bool hoverHeldBack() const;
  // The navigation ended: a hover held back during it is picked once where
  // the pointer is (mitcad#3481).
  void resumeHover();
  // The last button held on the view went up.
  void buttonsReleased();
  // The view's camera and size now; why the rendered image no longer
  // fits the view (its camera or size changed), or nothing.
  ViewPose viewPose() const;
  QString renderedImageStale() const;
#ifdef __APPLE__
  void releaseRenderedSurfaceContext();
#endif
  // Rebuilds the grid's lines when the zoom changes their step or the view
  // nears their edge (or always with `force`).
  void updateGrid(bool force = false);
  // The hidden-edge styles' dash period for the camera now
  // (view/AnchoredDashes.hpp, mitcad#2661): kept while the zoom stays near
  // its step; logged when it changes. The hidden edge style's (mitcad#3313):
  // Wide and Close Dashes 15 % longer and shorter than Normal Dashes, 0 for
  // Solid Line (the edges whole).
  double hiddenDashPeriodNow();
  // Lays the hidden edges' dashes again where the period changed (a zoom);
  // a pan or an orbit keeps them, as they are on the edges. With `restyle`
  // (a new hidden edge style) every body's are laid again, in
  // hiddenEdgeColor.
  void updateHiddenEdgeDashes(bool restyle = false);
  // The construction curves behind faces in the hidden-edge styles
  // (mitcad#8053), as the bodies' hidden edges: each with a presentation of
  // its own in their layer, dashed along each connected run and never
  // picked, and the curve itself in the layer after it, against the faces'
  // depth. None in another style, under a rendered image, for a curve drawn
  // pale, and for a selected one whose copy Selection Through Bodies draws.
  void updateCurvesBehindFaces();
  // The colour of the edges behind faces: HiddenEdge for the dashes; for a
  // Solid Line HiddenEdgeSolid, its dark value only on the dark paper of
  // Wireframe with Hidden Edges (Shaded with Hidden Edges draws it over the
  // body's light faces whatever the background).
  Quantity_Color hiddenEdgeColor() const;
  // A body's plain edges' colour and width in device pixels (mitcad#3839):
  // Body edge color and width, or the default look under an edited sketch.
  Quantity_Color plainEdgeColor(const BodyEntry& entry) const;
  double plainEdgeWidth(const BodyEntry& entry) const;
  // The colour of a body's edges where the wireframe styles draw them
  // (Wireframe's lines, the paper styles' outlines and edges in sight;
  // mitcad#5819), for a body drawn in `color` (its appearance's or, with
  // `componentColors`, the palette's): `color` darker, or plainEdgeColor
  // without one; plainEdgeColor for every body with Ignore body
  // appearances in wireframe styles on, unless the palette draws it or a
  // sketch is edited over it.
  Quantity_Color wireEdgeColor(const BodyEntry& entry, const QColor& color, bool componentColors) const;
  // Logs the plain edges' look when it changes ("View body edges: ...").
  void logBodyEdges();
  // Model units a device pixel at the camera's target; 0 without a view
  // size yet.
  double modelPerDevicePixel() const;
  // The sketch curves' dash period for the camera now (mitcad#3076), kept
  // while the zoom stays near its step as the hidden edges' is; where it
  // changed (a zoom), every patterned sketch line (SketchDashLines: the
  // curves, halos, copies through the bodies, highlights) is laid again
  // and "View sketch dashes laid again" logged. A pan or an orbit lays
  // none: the dashes are on the curves.
  void updateSketchDashes();
  // The milling outline picks' lines and rims (AF3b P4) lifted toward the
  // camera by kOutlinePickLift logical pixels' worth of the scene, so that
  // the faces they lie between (a pocket's floor and wall) no longer hide
  // half of a wide line; placed again when the camera turns or zooms, before
  // each frame (handleViewRedraw), and logged "View outline picks lifted:
  // <n> lines by <mm> mm".
  void updateOutlinePickLift();
  void liftOutlinePickLine(const occ::handle<AIS_Shape>& object);
  // Gives a sketch line (a SketchDashLines; nothing for another object)
  // its pattern with the view's period, `width` its line's width in device
  // pixels (mitcad#3076).
  void setSketchDash(const occ::handle<AIS_Shape>& object, SketchDash dash, double width) const;
  // A sketch curve's lines as styleSketchEntity gives them, or as
  // styleSketchThrough gives its faint copy through the bodies (`through`):
  // found on the window's thread, then given to the object on any thread
  // (applySketchCurveStyle reads nothing of the view; mitcad#5257: a dense
  // drawing's new entities and copies styled on all cores).
  struct SketchCurveStyle {
    Quantity_Color color;
    double width = 0.0;
    SketchDash dash = SketchDash::Solid;
    double inset = 0.0;  // setSketchDash's share laid short
    double period = 0.0; // the view's dash period
    bool through = false;
    bool operator==(const SketchCurveStyle& other) const {
      return color.Red() == other.color.Red() && color.Green() == other.color.Green() &&
             color.Blue() == other.color.Blue() && width == other.width && dash == other.dash &&
             inset == other.inset && period == other.period && through == other.through;
    }
  };
  SketchCurveStyle sketchCurveStyle(const occ::handle<AIS_Shape>& object, const SketchEntityLook& look,
                                    bool through) const;
  static void applySketchCurveStyle(const occ::handle<AIS_Shape>& object, const SketchCurveStyle& style);
  // Its dashes alone, each line's own.
  static void laySketchDash(const occ::handle<AIS_Shape>& object, const SketchCurveStyle& style);
  // A curve's copy through the bodies' style from the style found for it
  // with `through` (sketchThroughStyle's curves, and the copies the open's
  // build makes, mitcad#5392).
  SketchThroughStyle sketchThroughStyleOf(const SketchCurveStyle& curve) const;
  // Whether a shown entity has its copy through the bodies now
  // (updateSketchThrough's test).
  bool sketchThroughWanted(const occ::handle<AIS_Shape>& object, const SketchEntityLook& look) const;
  void remove(const occ::handle<AIS_Shape>& object);
  // A displayed object's active modes kept when they are the ones wanted,
  // in the context and its selector (mitcad#5335: deactivated and
  // activated again, each of a dense drawing's entities at each display
  // and filter change); else every mode deactivated first, as before.
  void activatePicking(const occ::handle<AIS_Shape>& object);
  // Every pickable object's modes for the kinds taken now; the sketch
  // entities only when those kinds or the pixel ratio changed since the
  // last pass (mitcad#5392), but those with a pick priority of their own.
  void activateAllPicking();
  // Whether a sketch entity's picks carry a priority activatePicking gives
  // them (a construction curve, a text's outline), which a redisplay of
  // the entity loses.
  bool ownPickPriority(const occ::handle<AIS_Shape>& object) const;
  // What activateAllPicking last gave the sketch entities (mitcad#5392).
  struct EntityPicks {
    bool curves = false;
    bool points = false;
    qreal ratio = 0.0;
    bool operator==(const EntityPicks& other) const {
      return curves == other.curves && points == other.points && qFuzzyCompare(ratio, other.ratio);
    }
  };
  std::optional<EntityPicks> m_entityPicks;
  // The sketch entities whose picks carry a priority of their own
  // (ownPickPriority), found by activateAllPicking's first pass after the
  // entities changed (setSketchEntities clears it), so that its later
  // passes with the same kinds go through these only (mitcad#5495: all
  // 50 192 of a dense drawing were still looked at, some 27 ms each pass,
  // four times on the way into sketch mode).
  std::vector<occ::handle<AIS_Shape>> m_sketchOwnPriority;
  bool m_sketchOwnPriorityKnown = false;
  std::optional<SelectionItem> itemFor(const occ::handle<SelectMgr_EntityOwner>& owner) const;
  // itemFor's naming itself; itemFor keeps its answers while a window's pick
  // is applied (m_windowNames).
  std::optional<SelectionItem> nameOwner(const occ::handle<SelectMgr_EntityOwner>& owner) const;
  // The kind itemFor gives an owner, without naming it (no name looked up,
  // no geometry asked); none for an owner that is not the model's. An owner
  // itemFor cannot name (a face without a name) still has its kind here.
  std::optional<SelectKind> ownerKind(const occ::handle<SelectMgr_EntityOwner>& owner) const;
  // The model's item an owner belongs to while the edited sketch's curves
  // and points come first in picks (sketch mode, mitcad#2729: not while an
  // input puts sketches behind the bodies or takes profiles); otherwise, and
  // for what is not the model's (the orientation cube), null. A body's
  // face, edge or vertex gives the body's item.
  const SelectionItem* editedSketchPickItem(const occ::handle<SelectMgr_EntityOwner>& owner) const;
  // The owner a hover at the device pixel would detect (MoveTo's choice:
  // the first under it that the context's filters take, nothing where the
  // topmost is filtered out with SelectMgr_PickingStrategy_OnlyTopmost),
  // without highlighting it or changing the context's detected owner
  // (mitcad#2062: pickPoints() tries thousands of pixels on a large
  // design, and each new owner MoveTo highlighted built its highlight).
  // The main selector keeps this pick's results (pickedPoint(), accepts()).
  occ::handle<SelectMgr_EntityOwner> detectQuietly(const NCollection_Vec2<int>& pixel);
  // Where the last click hit an owner, in its object's own coordinates.
  std::optional<std::array<double, 3>> pickedPoint(const occ::handle<SelectMgr_EntityOwner>& owner) const;
  // The same in the design's coordinates.
  std::optional<gp_Pnt> pickedWorldPoint(const occ::handle<SelectMgr_EntityOwner>& owner) const;
  // The main selector's point of its pick `rank` in the design's
  // coordinates: OCCT's, or with setExactFacePicks a face's exact one.
  gp_Pnt pickedPointOf(int rank) const;
  // Ends a drag of a component (mitcad#55), cancelled or where it is.
  void endOccurrenceDrag(const QPointF& position, bool cancelled);
  // The pointer at `position` for the component drag's owner; none where
  // the line of sight misses the plane. On the press's own pixel it is the
  // grabbed point itself (mitcad#6065): the pick's point lies up to its
  // pixel tolerance off that line, so a drag brought back to where it
  // started moved the component by about a pixel.
  std::optional<OccurrencePointer> occurrencePointer(const QPointF& position) const;
  // True (and logged) when the view has no window because its graphics
  // never attached (mitcad#2125): a press or release (`what`) there does
  // nothing, as OCCT's picking would crash (mitcad#2295).
  bool ignoresClickWithoutGraphics(const QMouseEvent* event, const char* what) const;
  bool accepts(const occ::handle<SelectMgr_EntityOwner>& owner) const;
  // accepts() without the pixel's record of owners (m_pixelAccepts).
  bool acceptsOwner(const occ::handle<SelectMgr_EntityOwner>& owner) const;
  // edgeSight() counted in the search's cost (m_searchCost, mitcad#5772).
  EdgeSight countedEdgeSight(const occ::handle<SelectMgr_EntityOwner>& owner) const;
  // Whether the first item of the filter's kinds under the pointer before
  // `plane` in the pick's order is a face the pick refuses (setPlanePickCue,
  // mitcad#3231): what a click there would hit without the input's test,
  // as untestedClickItem() finds it.
  bool refusedFaceBefore(const occ::handle<SelectMgr_EntityOwner>& plane) const;
  // Whether a face that hides what lies behind it (setRefusedFacesHide) is
  // under the pointer before `face` in the pick's order.
  bool behindHidingFace(const occ::handle<SelectMgr_EntityOwner>& face) const;
  // The mark of the plane under the pointer as the hover found it
  // (setPlanePickCue): drawn, moved to another plane or taken away.
  void updatePlaneHoverCue();
  // setPointPickCue (mitcad#3544, view/PointPickCueView.cpp): the point a
  // click on `owner` takes, in the design's coordinates as drawn (a
  // vertex's or a point's place, a circular edge's centre; else where the
  // last pick found the pointer on it); the mark of the hovered one drawn
  // again; the mark at `at` (none: taken away), logged as `item`'s; the
  // close-up opened beside the pick list (openPickList) and closed with it.
  std::optional<gp_Pnt> pointPickAt(const occ::handle<SelectMgr_EntityOwner>& owner) const;
  void updatePointHoverCue();
  void setPointCueAt(const std::optional<gp_Pnt>& at, const QString& item);
  QColor pointCueTint() const;
  void openPickCloseUp();
  void closePickCloseUp();
  // Selection scopes (mitcad#217): the kinds pickable now (the expanded
  // ones while Shift is held), Shift's state (`hover`: pick again where the
  // pointer is), whether a point of the design is behind a face of a shown
  // body seen from the camera, and which part of an edge a click (at its
  // picked point) or the last window (its samples inside) hit.
  SelectFilter activeKinds() const;
  void setShiftHeld(bool held, bool hover);
  // A Shift release read while a click was still to be picked, applied once
  // the frame has picked it (m_shiftReleaseDeferred, mitcad#2189).
  void applyDeferredShiftRelease();
  // The whole picks of Alt and Alt+Shift (mitcad#8142, setWholePick).
  // wantedWholePick: what these keys pick now; picksWhole: whether the pick
  // looks for bodies only (not for a context menu); wholeItem: the item taken
  // for a body found. followWholePickKeys: the keys held changed (hover: with
  // the pointer resting, which picks again there); while a button is down or
  // a click waits for its frame they are kept (m_wholePickNext) and applied
  // after it (applyDeferredWholePick), so that the click takes what its press
  // showed. refreshWholePick: the filter changed, the same keys asked again.
  WholePick wantedWholePick(Qt::KeyboardModifiers keys) const;
  bool picksWhole() const { return m_wholePick != WholePick::None && !m_contextPick; }
  SelectionItem wholeItem(const SelectionItem& item) const;
  void wholePickKey(const QKeyEvent& key);
  void followWholePickKeys(Qt::KeyboardModifiers keys, bool hover);
  void applyWholePickKeys(Qt::KeyboardModifiers keys, bool hover);
  void applyDeferredWholePick();
  bool refreshWholePick();
  void bindWholePickClicks();
  // Where the pointer rests on the view (widget pixels); none when it left
  // it, never was on it, or is over a card.
  std::optional<QPointF> restingPointer() const;
  // The view's window is the active one, or a floating panel's of it.
  bool viewWindowActive() const;
  bool occluded(const gp_Pnt& point) const;
  EdgeSight edgeSight(const occ::handle<SelectMgr_EntityOwner>& owner) const;
  EdgeSight windowSight(const TopoDS_Edge& edge, const gp_Trsf& toWorld) const;
  // A window selection of whole bodies (only bodies pickable, mitcad#1275):
  // each pickable body (and a body's highlight) whose box, seen from the
  // camera, lies wholly inside the window is taken as picked and one wholly
  // outside as not, both without OCCT's pick, which tests their triangles;
  // only the bodies the window crosses are left to it. Logs "Window pick by
  // bounds: <i> inside, <o> outside, <c> crossing". restoreWindowDecided
  // makes them pickable again (the selection reported or given up).
  void decideWindowByBounds();
  void restoreWindowDecided();
  // A body's box where the view shows it (its occluder's, made when first
  // needed).
  const Bnd_Box& placedBox(const BodyEntry& entry) const;
  void sceneChanged();
  // Asks for a frame (update()). The view handles its events (picks,
  // camera animations) while it draws a frame; where Qt never exposes the
  // window, so that update() paints nothing (Windows session 0, where the
  // UI tests run over SSH), the frame is drawn directly instead.
  void requestFrame();
  // Trackpad navigation: a two-finger scroll (wheelEvent), and the pinch,
  // rotation and smart zoom gestures (event, every scheme).
  void trackpadScroll(QWheelEvent* event);
  void nativeGesture(QNativeGestureEvent* event);
#ifdef Q_OS_MACOS
  bool macTrackpadTouch(QTouchEvent* event);
  void resetMacTrackpadTouch();
  void finishMacThreeFingerSlide();
#endif
  // Three fingers slid on a trackpad (mitcad#3398), from nativeGesture: a
  // step of `delta` pixels at `position`, as the navigation's Three-finger
  // scroll row says.
  void threeFingerSlide(const QPointF& position, const QPointF& delta, quint64 timestamp);
  // Ends the drag that a scroll is passed to the view as (pan or orbit).
  void endScrollDrag();
  // A pointer move with every button up and the keys of a Pointer move
  // row held (mitcad#2784): a drag of the left button with keys no one
  // presses, from where the keys' gesture began, as a trackpad scroll's.
  // True when the move was the gesture's (it started, went on or changed
  // its action); false when the view handles it as a hover.
  bool pointerMoveNavigation(const QMouseEvent* event);
  // Whether a pointer move gesture with `keys` may start at `position` now:
  // the view's window active, no text field taking the keyboard (but a 2D
  // sketch tool's value field over the view), no sketch tool taking the
  // pointer (a 2D sketch tool's leaves `keys` without the key that pauses
  // its alignment hints, mitcad#4771), nothing covering the view there.
  bool pointerMoveAllowed(const QPointF& position, Qt::KeyboardModifiers keys) const;
  // Ends the pointer move gesture (its button up where it got to): its
  // keys changed, a button was pressed, a scroll came, the pointer left
  // the view or the view lost the keyboard.
  void endPointerMove();
  // Moves a trackpad orbit's drag part of the way to where its scroll has
  // got to, by the time since the last step: called by each scroll event and
  // each frame, so that the orbit glides rather than turning a whole scroll
  // step at once.
  void stepScrollGlide();
  // Passes an orbit drag's position (device pixels) to OCCT's orbit with its
  // fractions of a pixel, which UpdateMousePosition rounds away; false when
  // no orbit is under way.
  bool refineOrbit(const QPointF& device);
  // Rolls the view about its direction of sight (clockwise positive, as Qt's rotation
  // gesture counts).
  void rollView(double degrees);
  // Roll near the edge (mitcad#5006, view/OrbitRoll.hpp): as an orbit
  // starts, whether it rolls (the setting on, an orbit style other than
  // Turntable, a mouse drag's press in the band along the view's edges);
  // while it turns, the roll by the angle the pointer swept about the
  // view's centre since the last move. False when it does not roll.
  bool edgeRollOrbit(const occ::handle<V3d_View>& view, bool lockZUp);
  // The orbit styles MitCad turns itself (mitcad#5956, view/OrbitTurn.hpp:
  // Trackball Classic, Trackball, Rounded Arcball): a mouse orbit drag's
  // and the trackpad's scroll orbit's moves, each turning the camera about
  // the orbit's center by its step. False when the orbit is OCCT's own (Free,
  // Turntable, the orientation cube's drag, Z up locked).
  bool styledOrbit(const occ::handle<V3d_View>& view, const gp_Pnt& point, bool lockZUp);
  // The arrow, the sketch pen or the sketch tool's precision cursor for the
  // screen's ratio (viewCursor in framework/Cursors.hpp); `log` tells which
  // (for UI tests), not each snap.
  void updateCursor(bool log);
  // Logs the cursor outside a sketch tool: "3D view cursor: arrow" (hand,
  // move) or "3D view cursor: high-contrast arrow, hot spot 2,2, 24x24,
  // ratio 2, 48x48 device pixels" (mitcad#3368); while the sketch pen is
  // shown, its line (logSketchPen).
  void logViewCursor() const;
  // Whether the idle sketch pen is shown (mitcad#3609): a sketch edited,
  // no sketch tool, no hand and no move cursor.
  bool sketchPenShown() const;
  // "Sketch cursor: pen, hot spot 2,21, 24x24, ratio 2, 48x48 device
  // pixels" (", high contrast" after it with the preference).
  void logSketchPen() const;

#if !defined(_WIN32) && !defined(Q_OS_MACOS) && !defined(MITCAD_OCCT_EGL)
  // Qt 6 makes the widget's context current on an offscreen pbuffer, but
  // OCCT's GLX backend needs an X11 window to make the context current on.
  // This hidden window is created with the context's own format, so the two
  // are compatible. OCCT built for EGL (mitcad#2031) takes the surface Qt
  // made current instead and needs no window.
  std::unique_ptr<QWindow> m_glxWindow;
#endif
  occ::handle<V3d_Viewer> m_viewer;
  occ::handle<V3d_View> m_view;
  // The sketch view's signals (viewSignals, mitcad#5845), made at the first
  // call.
  SketchViewSignals* m_sketchViewSignals = nullptr;
  occ::handle<AIS_InteractiveContext> m_context;
  occ::handle<AIS_ViewCube> m_orientationCube;
  // The body that stands for the cube (mitcad#5825) and its colours
  // (mitcad#6379); null: the cube.
  void drawCubeBody(std::shared_ptr<const CubeBodyMesh> mesh, const CubeBodyColors& colors);
  std::shared_ptr<const CubeBodyMesh> m_cubeBodyMesh;
  CubeBodyColors m_cubeBodyColors;
  int m_cubeBodyColorsLogged = 0; // how many distinct ones the log told last
  // The shape it was meshed from (setCubeBody); null for the cube and for a
  // body shown from its kept copy.
  TopoDS_Shape m_cubeBodyShape;
  // Its occurrence's placement (mitcad#5886).
  gp_Trsf m_cubeBodyPlacement;
  // The cube's part the hover picked as last logged, with
  // MITCAD_LOG_ORIENTATION_CUBE set ("Orientation cube hover front",
  // mitcad#5886); -1: none, or the hover cleared since.
  int m_cubeHoverLogged = -1;
  QString m_cubeHoverDrawn; // logCubeHoverDrawn's last line
  occ::handle<SelectMgr_Filter> m_pickFilter;
  std::map<std::string, BodyEntry> m_bodies;
  // The bodies set aside (parkOrRemoveBody, mitcad#5397) and the changes of
  // the bodies so far.
  std::vector<ParkedBody> m_parkedBodies;
  std::uint64_t m_bodyChanges = 0;
  // Groups far apart (updateViewGroups, mitcad#7093): their boxes, whether
  // the bodies changed since, and what the layers are drawn about.
  std::vector<Bnd_Box> m_viewGroups;
  bool m_viewGroupsStale = false;
  gp_XYZ m_layerOrigin{0.0, 0.0, 0.0};
  QString m_loggedParkedBodies;
  // The bodies' edge copies and mesh copies by their shapes' data, for
  // drawBody() to share them with another place of the same shape
  // (mitcad#4664, view/SharedByShape.hpp).
  SharedByShape<ViewEdges> m_sharedEdges;
  SharedByShape<MeshShading> m_sharedMeshShading;
  // The bodies that left m_bodies while the view may not mesh them
  // (mitcad#4652, view/ViewTessellation.hpp's UnmeshableBodies): held
  // weakly, for the guard of highlights of their faces (unmeshableFaces)
  // once they are hidden. Made when a body is first removed (removeBody).
  std::unique_ptr<UnmeshableBodies> m_leftBodies;
  // The instanced copies' sets by their look (mitcad#3742, instanceLook()),
  // whether showBody left bodies to showInstancedCopies(), and the log line
  // last written.
  std::map<std::string, InstanceSet> m_instanceSets;
  bool m_instancesPending = false;
  QString m_loggedInstances;
  QStringList m_ghosts; // setGhosts()
  // Inactive ghosts (mitcad#420): the scope, the setting, the sketch
  // entities, profiles and datums drawn pale, and the log line last written.
  ActiveScope m_activeScope;
  bool m_ghostInactive = true;
  InactiveOpacity m_inactiveOpacity; // setInactiveOpacity(), setIndividualOpacity()
  bool m_activePickPriority = true; // setActivePickPriority()
  bool m_planesBehind = false;       // setPlanesBehind()
  bool m_planesByDepth = false;      // setPlanesByDepth()
  bool m_sketchesBehind = false;     // setSketchesBehind()
  bool m_openingEdges = false;       // setOpeningEdges()
  bool m_edgesFirst = false;         // setEdgesFirst()
  QString m_sketchKept;              // its sketch that keeps its place
  bool m_profilesFirst = false;      // setProfilesFirst()
  // The regions' copies through the bodies and their outlines are to be made
  // again since an input stopped taking profiles: before the next frame, for
  // those still shown then (settleProfiles, mitcad#6402).
  bool m_profilesUnsettled = false;
  bool m_profilesAwaited = false; // setProfilesAwaited()
  bool m_curvesBehindProfiles = false; // setCurvesBehindProfiles()
  bool m_textOutlinesBehindLetters = false; // setTextOutlinesBehindLetters()
  QString m_profilesOfFirst;         // setProfilesOfFirst()
  std::set<ProfileKey> m_profilesInOwnPlanes; // setProfilesInOwnPlanes()
  // Whether `owner` is a region of the sketch setProfilesOfFirst names
  // (`first`), or a region of another sketch while it names one; neither
  // for a profile in a plane of its own.
  bool profileOfFirstSketch(const occ::handle<SelectMgr_EntityOwner>& owner, bool first) const;
  std::set<const AIS_InteractiveObject*> m_inactiveObjects;
  QString m_loggedInactiveGhosts = QStringLiteral("none");
  QString m_loggedInactiveOpacity = QStringLiteral("none"); // mitcad#8085
  // Transparent bodies (mitcad#1093): "<uid>@<occurrence>" of each shown
  // one, for the pick order, and the log line last written.
  std::set<std::string> m_transparentBodies;
  QString m_loggedTransparent = QStringLiteral("none");
  // Their keys as last logged ("View transparent bodies: ...", mitcad#3286).
  QString m_loggedTransparentKeys = QStringLiteral("none");
  // How see-through their faces are drawn (setTransparentLevel, 0.05 to
  // 0.95), and the see-through log line last written (mitcad#3250).
  double m_transparentLevel = 0.75;
  QString m_loggedSeeThrough = QStringLiteral("none");
  // The view's lights (the constructor): the ambient light and the Main
  // light, Backlight and Fill light (ViewLightRole's order) as setLighting
  // sets them (mitcad#4698), at the share of the standard brightness they
  // light with (setShadedBrightness, mitcad#3285).
  occ::handle<V3d_Light> m_ambientLight;
  std::array<occ::handle<V3d_Light>, kViewLightCount> m_directionalLights;
  ViewLighting m_lighting = ViewLighting::defaults();
  int m_shadedBrightness = 100;
  // The orientation cube's own lights (mitcad#5368, GitHub
  // mitcad/Mitcad#1713): the same four kinds, always as
  // ViewLighting::defaults() whatever Light sources holds, at
  // m_shadedBrightness as the view's, in a light set of their own that the
  // cube's layer (m_cubeLayer) lights it with. With the view's lights a
  // dimmed or coloured Light sources sank the dark glass into a dark
  // background.
  occ::handle<V3d_Light> m_cubeAmbientLight;
  std::array<occ::handle<V3d_Light>, kViewLightCount> m_cubeDirectionalLights;
  occ::handle<Graphic3d_LightSet> m_cubeLights;
  // The lights' colors, directions and on/off from m_lighting at
  // m_shadedBrightness, and the cube's from the defaults at it.
  void applyLights();
  // How much of the selection's fill color its lit faces reflect
  // (mitcad#5422, litFillMaterial): 1 / brightestLight of the view's lights,
  // at most 1, so that no selected face shows more than the fill's color;
  // set by applyLights, which draws the selection again when it changes.
  double m_selectionFillReflectance = 1.0;
  QString m_loggedFaded = QStringLiteral("none"); // logFaded
  QString m_loggedTranslucent = QStringLiteral("none"); // logTranslucent (mitcad#3256)
  std::map<ProfileKey, occ::handle<AIS_Shape>> m_profiles;
  // The profiles drawn without fill (setProfiles, mitcad#2194), and the
  // log line last written of them.
  std::set<const AIS_InteractiveObject*> m_unfilledProfiles;
  QString m_loggedUnfilled = QStringLiteral("none");
  std::vector<occ::handle<AIS_Shape>> m_sketchEntities;
  // Sketch entities and regions taken off the view, freed in slices once the
  // change shows (view/LateRelease.hpp, mitcad#6402), and the lists the
  // entities were made of.
  LateRelease<occ::handle<AIS_Shape>> m_goneSketchObjects;
  LateRelease<occ::handle<AIS_Shape>> m_goneProfiles;
  LateRelease<SketchEntityDisplay> m_goneSketchDisplays;
  QTimer* m_releaseTimer = nullptr;
  void startRelease();
  void releaseGoneSlice();
  // What draws them and their copies through the bodies (mitcad#5257): a
  // few batch objects per layer; each entity is displayed in
  // SketchEntityShape::kBatchedMode (drawing nothing itself) and stays
  // pickable and highlighted as its own object. Computed again before a
  // frame or a fit (syncSketchBatches).
  std::unique_ptr<SketchEntityBatches> m_sketchBatches;
  // The batch objects and members last logged.
  std::pair<std::size_t, std::size_t> m_loggedSketchBatches{0, 0};
  // The changed batches computed and their line logged ("View sketch
  // batches:"), from sceneChanged, paintView and the fits.
  void syncSketchBatches();
  // The shown sketch entities by "<sketch>/<id>@<occurrence>", with their
  // signatures. Hashed (mitcad#5392): a dense drawing's open put 50 192
  // keys into an ordered tree one by one, and each refresh found them
  // there and moved them over; an entity found in any occurrence takes
  // the least key, as the tree's first did (firstSketchEntityKey).
  struct SketchKeyHash {
    std::size_t operator()(const QString& key) const noexcept { return static_cast<std::size_t>(qHash(key)); }
  };
  using SketchEntityKeys = std::unordered_map<QString, std::pair<QString, occ::handle<AIS_Shape>>, SketchKeyHash>;
  SketchEntityKeys m_sketchEntityKeys;
  // Their entries in m_sketchEntities' order (mitcad#6489; a hashed map's
  // entries stay where they are while it grows), and whether a list is the
  // one shown by them: the same entities with the same signatures in the
  // same order. Then each keeps its place, and keepSketchEntities gives it
  // only what follows the view: pale outside the active component, its copy
  // through the bodies, its halo on a dark face.
  std::vector<const SketchEntityKeys::value_type*> m_sketchEntityEntries;
  bool sameSketchEntities(const std::vector<SketchEntityDisplay>& entities) const;
  void keepSketchEntities(const std::vector<SketchEntityDisplay>& entities);
  // The entry of the least key that starts with `prefix`, or end().
  SketchEntityKeys::const_iterator firstSketchEntityKey(const QString& prefix) const;
  // How each of them is drawn, for restyleSketchEntities(). This map and
  // the others by object below are hashed (mitcad#5392): a dense drawing's
  // 50 192 entities were looked up in each of them, through ordered trees,
  // several times per entity on the open's build; nothing reads them in
  // an order of their own (the objects' addresses ordered them anyway).
  std::unordered_map<const AIS_InteractiveObject*, SketchEntityLook> m_sketchEntityLooks;
  // Their halos (mitcad#302), not pickable, drawn before the entities.
  std::unordered_map<const AIS_InteractiveObject*, occ::handle<AIS_Shape>> m_sketchEntityHalos;
  // The edited sketch drawn through the bodies (mitcad#1762): its uid
  // (setSketchThrough), the faint copies of its shown entities, not
  // pickable, and the log line last written.
  QString m_throughSketch;
  std::unordered_map<const AIS_InteractiveObject*, occ::handle<AIS_Shape>> m_sketchEntityThrough;
  // The style each copy was last given, by its entity (mitcad#4966).
  std::unordered_map<const AIS_InteractiveObject*, SketchThroughStyle> m_sketchThroughStyles;
  // Copies given another style and computed again, counted for the line
  // "Timing display sketch entities" (mitcad#4966).
  int m_sketchThroughRestyled = 0;
  QString m_loggedSketchThrough = QStringLiteral("none");
  // Every shown sketch through the bodies outside sketch mode (mitcad#1931,
  // setSketchesThroughBodies), the faint copies of the shown profiles' fills
  // by profile, and the log line last written.
  bool m_sketchesThroughBodies = true;
  std::map<ProfileKey, occ::handle<AIS_Shape>> m_profileThrough;
  QString m_loggedSketchesThrough;
  // The halos as last logged ("Sketch halos:").
  QString m_loggedSketchHalos;
  // The sketch layers' order and the sketch highlights as last logged
  // ("Sketch layers:", "Sketch highlights:", mitcad#897).
  QString m_loggedSketchLayers;
  QString m_loggedSketchHighlights;
  // The line types the sketch curves' highlights were drawn with, in
  // order, and as last logged ("Sketch highlight lines:", mitcad#1619).
  std::vector<Aspect_TypeOfLine> m_sketchHighlightLines;
  QString m_loggedSketchHighlightLines;
  // The shown sketches' colours as last logged ("Sketch colours:", for UI
  // tests; mitcad#286).
  QString m_loggedSketchColours;
  // Whether the sketches' points are drawn without markers (Show points
  // off, mitcad#1705, mitcad#1764), and the point markers as last logged
  // ("Sketch point markers:").
  bool m_sketchPointsHidden = false;
  // Show center points (mitcad#4705): whether centres keep their markers
  // while the points are hidden.
  bool m_sketchCentresShown = true;
  // An input takes sketch points (setSketchPointsTaken, mitcad#5963): the
  // points drawn as with Show points on.
  bool m_sketchPointsTaken = false;
  QString m_loggedPointMarkers;
  std::vector<occ::handle<AIS_Shape>> m_datums;
  // Of them, the construction curves drawn behind faces too
  // (DatumDisplay::behindFaces, updateCurvesBehindFaces): the presentation
  // behind them, null while none is drawn.
  struct CurveBehindFaces {
    occ::handle<AIS_Shape> curve;
    occ::handle<AIS_Shape> behind; // HiddenEdgeLines
    QString uid;
    QString occurrence;
  };
  std::vector<CurveBehindFaces> m_curvesBehind;
  Quantity_Color m_curvesBehindColor;
  QString m_loggedCurvesBehind = QStringLiteral("none");
  std::vector<occ::handle<AIS_Shape>> m_highlights;
  // Of them, the outline picks' lines and rims with their own placement
  // (updateOutlinePickLift, AF3b P4), and the camera they were lifted for.
  std::vector<std::pair<occ::handle<AIS_Shape>, gp_Trsf>> m_outlinePickLines;
  QString m_outlinePickLift;
  std::size_t m_loggedOutlinePickLines = 0;
  double m_loggedOutlinePickLiftMm = 0.0;
  // The selection highlights of profiles among them (mitcad#1222), whose
  // layer follows setProfilesFirst().
  std::vector<occ::handle<AIS_Shape>> m_profileHighlights;
  // Of them, those drawn while an input takes profiles (mitcad#6402): kept
  // where the next highlights begin with the same ones.
  RegionHighlights<occ::handle<AIS_Shape>> m_regionHighlights;
  RegionHighlightLook regionHighlightLook() const;
  // A dense sketch set aside (mitcad#6402, OcctViewerSketchesAside.cpp,
  // app/command-notes/dense-sketch-picks.md): its entities, its regions and
  // the regions' highlights, taken off the view as the command that used them
  // ends, are kept as they were drawn and shown again when the same ones are
  // asked for. They wait for a few changes of the bodies, as the bodies set
  // aside do, and go at a change of the look they are drawn in.
  //
  // The entities: their entries of the view's maps, their batches erased.
  // They stay in the context, their picks off, and cost no frame anything.
  struct SketchEntitiesAside {
    double dashPeriod = 0.0;
    std::uint64_t change = 0; // m_bodyChanges then
    std::vector<std::unordered_map<const AIS_InteractiveObject*, PickInfo>::node_type> infos;
    std::unique_ptr<SketchEntityBatches> batches;
    SketchEntityKeys keys;
    std::vector<const SketchEntityKeys::value_type*> entries;
    std::vector<occ::handle<AIS_Shape>> objects;
    std::vector<occ::handle<AIS_Shape>> ownPriority;
    bool ownPriorityKnown = false;
    std::unordered_map<const AIS_InteractiveObject*, SketchEntityLook> looks;
    std::unordered_map<const AIS_InteractiveObject*, occ::handle<AIS_Shape>> halos;
    std::unordered_map<const AIS_InteractiveObject*, occ::handle<AIS_Shape>> through;
    std::unordered_map<const AIS_InteractiveObject*, SketchThroughStyle> throughStyles;
  };
  std::unique_ptr<SketchEntitiesAside> m_sketchEntitiesAside;
  // Sets the shown entities aside when there are enough of them; their
  // sketches added to `sketches`.
  bool setSketchEntitiesAside(std::set<QString>& sketches);
  // Shows those set aside again when they are `entities`; else lets them go.
  bool takeSketchEntitiesBack(const std::vector<SketchEntityDisplay>& entities, std::set<QString>& sketches);
  // Lets them go; `cause`, a fixed phrase, for the log.
  void dropSketchEntitiesAside(QLatin1String cause);
  // Entities let go, taken out of the context in slices (releaseGoneSlice).
  std::vector<occ::handle<AIS_Shape>> m_sketchObjectsLeaving;
  // Entities shown again have no picks yet: given before the next frame or
  // pick, unless the command that shows them takes none of them anyway.
  bool m_entityPicksUnsettled = false;
  void settleEntityPicks();
  // The regions, by their faces.
  struct ProfilesAside {
    std::map<ProfileKey, occ::handle<AIS_Shape>> drawn;
    std::set<ProfileKey> unfilled;
    ProfileFillLook look;
    std::uint64_t change = 0;
  };
  ProfilesAside m_profilesAside;
  // Sets the profiles `gone` from the view aside when they are enough and
  // none is left there: `gone` is empty then.
  bool setProfilesAside(std::map<ProfileKey, occ::handle<AIS_Shape>>& gone);
  // The profile set aside with this key and face, null for none.
  occ::handle<AIS_Shape> takeProfileBack(const ProfileKey& key, const TopoDS_Shape& face);
  void dropProfilesAside();
  // The picked regions' highlights, by their item: noted as the input that
  // took them ends, `erased` once the next highlights leave them out.
  struct RegionAside {
    RegionHighlight region;
    occ::handle<AIS_Shape> drawn;
    bool erased = false;
  };
  struct RegionHighlightsAside {
    std::unordered_map<QString, RegionAside, SketchKeyHash> byItem;
    std::unordered_set<const AIS_InteractiveObject*> objects; // the `drawn` of them all
    RegionHighlightLook look;
    std::uint64_t change = 0;
  };
  RegionHighlightsAside m_regionHighlightsAside;
  void setRegionHighlightsAside();
  static QString regionKey(const SelectionItem& item);
  // A highlight the next ones leave out: removed, or only erased when it is
  // one noted there.
  void removeHighlight(const occ::handle<AIS_Shape>& highlight);
  // The highlight set aside that `wanted` would be drawn as now, null for
  // none.
  occ::handle<AIS_Shape> takeRegionHighlightBack(const RegionHighlight& wanted);
  void dropRegionHighlightsAside();
  // Lets go what waited too long (trimParkedBodies).
  void trimSketchesAside();
  // setHighlights' work. `keepRegions`: the regions' highlights that stay
  // the same are not drawn again; false when something of the view itself
  // changed and all are to be drawn with it.
  void showHighlights(const std::vector<HighlightDisplay>& highlights, bool keepRegions);
  // What setHighlights() drew last: drawn again when the background's tone
  // changes, as input lines have a variant for a dark one (mitcad#957).
  std::vector<HighlightDisplay> m_shownHighlights;
  // setHighlights' work (mitcad#1631): the highlights as drawn (a body's
  // faces or edges merged), how far it got, and what it logs once all are
  // drawn; the timer draws the next slice.
  struct HighlightBuild {
    std::vector<HighlightDisplay> units;
    std::size_t next = 0;
    std::size_t asked = 0; // the highlights given, with a shape
    std::size_t keptRegions = 0; // the first of its regions, drawn already (m_regionHighlights)
    std::size_t regions = 0;     // the regions gone through
    std::size_t regionsAgain = 0; // those shown again as set aside (takeRegionHighlightBack)
    int slices = 0;
    QElapsedTimer clock;
    bool logPlaces = false;
    QString sketch;
    QString bodies;
    QString profiles;
    QString places;
  };
  std::optional<HighlightBuild> m_highlightBuild;
  // The highlights that wait for a double-click's time (setHighlights,
  // mitcad#6402), and m_bodyChanges as the shown ones were drawn.
  std::vector<HighlightDisplay> m_waitingHighlights;
  QTimer* m_highlightWaitTimer = nullptr;
  std::uint64_t m_highlightsBodyChange = 0;
  QTimer* m_highlightTimer = nullptr;
  // MITCAD_TEST_HIGHLIGHT_STEP_MS: one highlight a slice, this long apart
  // (UI tests of Esc while they are drawn); -1 without it.
  int m_highlightStepMs = -1;
  bool m_drawingHighlights = false;
  // How long the last frame of the whole scene took to draw
  // (handleViewRedraw): each slice of highlights is shown by one, and works
  // about as long (view/HighlightSlice.hpp, mitcad#5721).
  qint64 m_sceneFrameMs = 0;
  void drawHighlightSlice();
  // The memory of a large selection's highlights given back once they are
  // gone (mitcad#6488, view/SelectionMemory.hpp): asked for by
  // setHighlights, done after the frame that no longer shows them, not
  // while others are drawn, the view is turned or a button is held (the
  // next frame asks again).
  QTimer* m_selectionMemoryTimer = nullptr;
  bool m_selectionMemoryWanted = false;
  void returnSelectionMemory();
  // The search trees of what can be picked, built ahead of the picks in
  // slices between events (buildPickTrees in PickContext.hpp, mitcad#5877):
  // started once a frame has shown what display() or activatePicking()
  // changed, never before it.
  QTimer* m_pickTreesTimer = nullptr;
  bool m_pickTreesWanted = false;  // what can be picked changed since it was gathered
  bool m_pickTreesQueued = false;  // gathered, not all built yet
  qint64 m_pickTreesNs = 0;        // the slices since it was gathered
  void startPickTrees();
  void buildPickTreesSlice();
  void drawHighlight(const HighlightDisplay& highlight);
  // A whole body's highlight as shadows of its presentations (faces, and
  // edges in sight where the style draws them apart): what they are made
  // from, none when it is not drawn so.
  struct ShadowSource {
    occ::handle<Graphic3d_Structure> presentation;
    bool edges = false;
  };
  std::vector<ShadowSource> shadowSources(const HighlightDisplay& highlight) const;
  bool drawHighlightShadows(const HighlightDisplay& highlight);
  // Whether the presentations of the bodies' faces draw no lines, their
  // edges in sight being drawn apart.
  static bool facesApart(const std::vector<ShadowSource>& sources);
  void eraseSelectionShadows();
  // After a scene change: the highlights drawn again when a body under
  // their shadows was drawn anew, moved or taken away.
  void refreshSelectionShadows();
  std::vector<occ::handle<Graphic3d_Structure>> m_selectionShadows;
  std::vector<std::pair<const void*, const void*>> m_selectionShadowSources;
  std::vector<HighlightDisplay> m_shadowedHighlights;
  // The presentation each of m_selectionShadows draws, and whether nothing
  // else was drawn for their highlights: then bodies that only stand
  // elsewhere take their shadows along (mitcad#8055, a drag's every step).
  // False when the highlights have to be drawn again.
  std::vector<occ::handle<Graphic3d_Structure>> m_selectionShadowParents;
  bool m_selectionShadowsAlone = true;
  bool moveSelectionShadows(const std::vector<std::pair<const void*, const void*>>& sources);
  // The selection through the bodies (mitcad#1956, setSelectionThroughBodies):
  // whether a highlight gets a copy, the copy of one drawn as an object
  // (`lines`: the polylines its highlight was drawn from; null for a whole
  // body), the setting, what was drawn (the items and the copies) and the
  // log line last written.
  bool wantsSelectionThrough(const HighlightDisplay& highlight) const;
  // Whether a highlight is a milling outline pick's line, drawn bolder
  // (HighlightDisplay::outline, AF3b P4).
  static bool isOutlinePickLine(const HighlightDisplay& highlight);
  void drawSelectionThrough(const HighlightDisplay& highlight, const ViewEdges* lines);
  // A whole body's copy as shadows of its faces' presentations (mitcad#6488).
  void drawSelectionThroughShadows(const HighlightDisplay& highlight, const std::vector<ShadowSource>& sources);
  void logSelectionThrough();
  // What a frame of the whole scene draws of the bodies (mitcad#6488), with
  // MITCAD_LOG_TIMING: logged as the bodies' objects change.
  void logSceneCost() const;
  bool m_selectionThroughBodies = true;
  QStringList m_selectionThroughItems;
  int m_selectionThroughCopies = 0;
  QString m_loggedSelectionThrough;
  // The section analysis' or Hide Above Sketch's plane as a clip plane that
  // keeps what the cut keeps (setSectionCaps), for the selection's copies
  // through the bodies, its faces' boundaries, its edges, a timeline hover
  // (mitcad#6985) and the cosmetic threads' rings (mitcad#8186); null
  // without a cut.
  occ::handle<Graphic3d_ClipPlane> m_sectionClip;
  // setSectionStandIn's plane and the objects it clips; null and none
  // without one.
  occ::handle<Graphic3d_ClipPlane> m_sectionStandIn;
  std::vector<occ::handle<AIS_InteractiveObject>> m_sectionStandInObjects;
  void endSectionStandIn();
  // A selection's faces as the view draws them while a section cuts bodies
  // (mitcad#6956): of each cut body the pieces its clip left of them, in
  // the body's coordinates, with its placement and the fill offset just in
  // front of its faces; and those on no cut body, placed, null for none.
  // `uncut`: a body's own faces, not pieces of them (facesAsDrawn), which no
  // clip was made of; not in `count`.
  struct CutFaces {
    struct Pieces {
      TopoDS_Shape faces;
      TopLoc_Location placement;
      Graphic3d_PolygonOffset offset;
      int count = 0;
      bool uncut = false;
    };
    std::vector<Pieces> pieces;
    TopoDS_Shape rest;
  };
  // Those of `shape`, placed as it is shown; none when no cut body has any
  // of its faces.
  std::optional<CutFaces> facesAsCut(const TopoDS_Shape& shape) const;
  // The same (with `clipped`: a section cuts bodies), and the faces on each
  // placed body (in a component) too, as that body has them, with its
  // placement (mitcad#7905): drawn from the very numbers the body is, a fill
  // has its faces' depth. With the placement in its points each is rounded
  // once more, and the depths differ in their last steps. None when no cut
  // or placed body has any of the faces.
  std::optional<CutFaces> facesAsDrawn(const TopoDS_Shape& shape, bool clipped) const;
  // The edges of `placed` (a highlight's shape, as it is shown) that lie on
  // bodies a section cuts, each with the pieces its body is drawn with
  // (mitcad#7648), for the highlight's lines to lie on the body's own; for
  // `drawn`, the same shape as its object has it, in that one's coordinates.
  // An edge without pieces (cut away) is not listed.
  std::vector<ViewEdgePieces> edgesAsCut(const TopoDS_Shape& placed, const TopoDS_Shape& drawn) const;
  // The faces of `shape`, placed as it is shown, by the body they are drawn
  // on (its key in m_bodies), for a highlight on several (mitcad#7107), and
  // the same faces as that body has them, not placed; and those on no body
  // drawn now, null for none.
  struct BodyFaces {
    struct OnBody {
      std::string key;
      TopoDS_Shape faces;
      TopoDS_Shape unplaced;
    };
    std::vector<OnBody> bodies;
    TopoDS_Shape rest;
  };
  BodyFaces facesByBody(const TopoDS_Shape& shape) const;
  // A hover look's faces on bodies a section cuts (mitcad#6985) or a
  // component places (facesAsDrawn), filled from those in `layer`; the rest at
  // `restOffset`; what is not a piece of a cut clipped.
  void drawHoverPieces(const CutFaces& cut, const Quantity_Color& color, float transparency,
                       const Graphic3d_PolygonOffset& restOffset, bool mayMeshRest, Graphic3d_ZLayerId layer);
  // The cut bodies the highlights were last drawn on: another clip of one
  // draws them again (setSectionCaps).
  std::vector<std::pair<std::string, std::weak_ptr<geometry::Shape>>> m_highlightedCuts;
  std::vector<std::pair<std::string, std::weak_ptr<geometry::Shape>>> cutBodies() const;
  // The pieces filled, as last logged ("View selection fills cut by the
  // section").
  int m_selectionCutPieces = 0;
  int m_loggedSelectionCutPieces = 0;
  // A hover look's ("View hover faces cut by the section").
  int m_hoverCutPieces = 0;
  int m_loggedHoverCutPieces = 0;
  // Of edges, drawn as the highlights' lines ("View highlight lines cut by
  // the section").
  int m_lineCutPieces = 0;
  int m_loggedLineCutPieces = 0;
  // The whole bodies highlighted, as last logged ("View body highlights:",
  // for UI tests: the bodies a command's selection input holds).
  QString m_loggedBodyHighlights = QStringLiteral("none");
  // A see-through preview's look, as last logged ("View new body ...: " and
  // "View preview (...): transparency ..., back faces culled|both sides
  // drawn", for UI tests, mitcad#1575).
  QString m_loggedPreviewBodyLook;
  // The textured bodies as logged ("View textured body <uid>: <n> textured
  // looks", for UI tests, mitcad#2186), each once.
  QSet<QString> m_loggedTexturedBodies;
  // The colour each normal body's edges take in each wireframe style as
  // last logged, by body (uid, "@occurrence" for a placed one) and style:
  // "View wireframe edges <body> (<style>): #rrggbb", for UI tests
  // (mitcad#5819).
  QHash<QString, QString> m_loggedWireEdges;
  // The mesh bodies' presentations as logged ("View mesh body <uid> shaded
  // from its copy: <how>", for UI tests, mitcad#2852), each once.
  QSet<QString> m_loggedMeshBodies;
  QString m_loggedPreviewLook;
  QString m_loggedOriginDrawing; // "View origin drawn: ..." (mitcad#1642)
  bool m_cullSeeThrough = true; // setSeeThroughCulling
  void logPreviewLook(const QString& what, bool culled);
  // The profiles highlighted with their faces, as last logged ("View
  // profile highlights:", for UI tests: every piece of a split region,
  // mitcad#410).
  QString m_loggedProfileHighlights = QStringLiteral("none");
  // Where faces, edges, vertices and datums are highlighted, as last logged
  // ("View highlight places:", with MITCAD_LOG_PICKS; mitcad#432).
  QString m_loggedHighlightPlaces = QStringLiteral("none");
  // What each pickable object shows; hashed (mitcad#5392), as the sketch
  // entities' maps: a dense drawing's entities are most of it. Whoever
  // needs an order sorts what it read (shownItems).
  std::unordered_map<const AIS_InteractiveObject*, PickInfo> m_pickInfo;
  occ::handle<AIS_Shape> m_preview;
  int m_previewMode = 1; // AIS_Shaded, or AIS_WireFrame for errors/measurement guides
  // setPlacedPreview's bodies and their objects, one per body and place
  // (mitcad#6717).
  std::vector<PlacedBody> m_placedBodies;
  std::vector<occ::handle<AIS_Shape>> m_placedPreview;
  QString m_loggedPlacingLook = QStringLiteral("none");
  // setTakenAway's things, and their objects with the display mode of each
  // (mitcad#8152); drawn again with the bodies, whose colors the outlines are
  // made for.
  std::vector<std::pair<SelectionItem, TopoDS_Shape>> m_takenThings;
  std::vector<std::pair<occ::handle<AIS_Shape>, int>> m_takenAway;
  QString m_loggedTakenAway = QStringLiteral("none");
  void drawTakenAway();
  // How far in front of what it covers the hover chain's fill is drawn.
  void offsetHoverChain();
  // Takes every preview away: setPreview's and what goes with it, and
  // setPlacedPreview's.
  void dropPreviews();
  // Draws m_placedBodies in the visual style there is now.
  void drawPlacedPreview();
  void logPlacingLook(const QString& look);
  // With MITCAD_LOG_BODY_LOOKS, for the UI tests (mitcad#6717): what the
  // view draws each body of the design in, read from its object, when it
  // changes: "View body looks: <body>[@<occurrence>] <appearance id, or
  // default> #rrggbb[, <n> faces <id> #rrggbb]; ...". And each body whose
  // object is in another look than it asks for (mitcad#6848): "View drawn
  // look differs: <body> <fault>". And what is drawn over them
  // (mitcad#6924): "View over the bodies: <drawnOver()>". Asked at every
  // change of the scene, so that the log names the step that changed a
  // body's look, also without a change of the bodies.
  void logBodyLooks();
  static bool bodyLooksLogged();
  QString m_loggedBodyLooks;
  QString m_loggedLookFaults;
  QString m_loggedDrawnOver = QStringLiteral("none");
  occ::handle<AIS_Shape> m_previewGuide; // setPreviewGuide's (mitcad#1979), wireframe
  occ::handle<AIS_Shape> m_previewReach; // setPreviewReach's (mitcad#6251), wireframe
  QString m_loggedPreviewReach = QStringLiteral("none");
  std::vector<occ::handle<AIS_Shape>> m_previewEdges; // setPreviewEdges' (mitcad#2521)
  occ::handle<AIS_Shape> m_previewEmphasis; // setPreviewEmphasis' (mitcad#5423)
  bool m_previewInterference = false; // the preview is PreviewStyle::Interference's
  bool m_previewWire = false;         // and PreviewStyle::MeasurementWire's (mitcad#7237)
  // setProvisional's (mitcad#636), and the frames drawn.
  occ::handle<AIS_InteractiveObject> m_provisional;
  quint64 m_framesDrawn = 0;
  occ::handle<AIS_Shape> m_sketchPreview;
  occ::handle<Graphic3d_Camera> m_savedCamera;
  SelectFilter m_filter;
  // setPickFilter's test, or setPickScope's (m_scoped).
  PickTest m_pickTest;
  std::function<bool(const SelectionItem&)> m_refusedFaceHides; // setRefusedFacesHide's
  bool m_pickingSuspended = false;
  // While picking is suspended: whether a hover was taken away or refused
  // (setPickingSuspended, mitcad#6488).
  mutable bool m_hoverMissed = false;
  bool m_exactFacePicks = false; // setExactFacePicks (mitcad#4114)
  // setUnselectable's (mitcad#3244): "<occurrence>\n<owner>" of each.
  QSet<QString> m_unselectable;
  // Its whole occurrences (mitcad#3292, kind Component): their paths.
  QStringList m_unselectableOccurrences;
  SelectFilter m_expandedFilter; // the kinds while Shift is held
  bool m_scoped = false;
  bool m_shiftHeld = false;
  // Shift released while a Shift+click waits for its frame's pick
  // (applyDeferredShiftRelease, mitcad#2189).
  bool m_shiftReleaseDeferred = false;
  // The whole picks of Alt (setWholePick, mitcad#8142): what is picked now,
  // the keys it follows, and keys changed while a click was under way.
  WholePickHooks m_wholePickHooks;
  WholePick m_wholePick = WholePick::None;
  Qt::KeyboardModifiers m_wholePickKeys;
  std::optional<Qt::KeyboardModifiers> m_wholePickNext;
  bool m_hoverRetell = false; // hovered() again, though the owner may be the same
  Qt::KeyboardModifiers m_pointerModifiers;
  bool m_contextPick = false; // a right click finds what a Shift+click would take
  // A window selection is being applied (from its release until the
  // selection is reported): its rectangle and direction.
  bool m_windowSelecting = false;
  QRectF m_windowRect;
  bool m_windowCrossing = false;
  // The look the window's rubber band was last drawn in while dragged
  // (handleSelectionPoly, mitcad#5419): logged when it changes, forgotten
  // when the band goes.
  QString m_windowBandLook;
  // A window selection of whole bodies decided by their boxes first
  // (decideWindowByBounds, mitcad#1275): the objects whose box the window
  // holds or misses, out of OCCT's pick until it reports (or the window is
  // given up), and the owners of those it holds, added to what it picks.
  std::vector<occ::handle<AIS_Shape>> m_windowDecided;
  std::vector<occ::handle<SelectMgr_EntityOwner>> m_windowInside;
  // While a window's own pick is applied (handleSelectionPoly, mitcad#5721):
  // what itemFor found of each owner, so that the filter (accepts) and
  // OnSelectionChanged name each once (they named every owner twice); the
  // owners live in OCCT's selection meanwhile, so their addresses do.
  mutable std::unordered_map<const SelectMgr_EntityOwner*, std::optional<SelectionItem>>* m_windowNames = nullptr;
  // While OCCT applies a window whose selection keeps one kind
  // (setWindowKeepsOneKind): the filter takes each owner of a kind the view
  // picks without naming or testing it; OnSelectionChanged tests them kind by
  // kind (windowItemsOfOneKind).
  bool m_windowKindsDeferred = false;
  std::function<bool()> m_windowKeepsOneKind;
  // The items of a window that keeps one kind (m_windowKindsDeferred): the
  // selected owners and the ones held by their boxes (m_windowInside), tested
  // and named kind by kind in preferredKindOrder() until a kind has items.
  // `owners` gets how many owners the window held.
  Selection windowItemsOfOneKind(std::size_t& owners);
  // With MITCAD_LOG_TIMING: from a window selection's release until the
  // frame that shows it (windowSelectionApplied).
  QElapsedTimer m_windowClock;
  bool m_windowShowPending = false;
  // logFirstFrame: what to log after the next frame, and since when.
  QString m_firstFrameOf;
  QElapsedTimer m_firstFrameClock;
  gp_Ax3 m_sketchPlane;
  bool m_sketchInput = false;
  bool m_sketchHintKeyNavigation = false; // setSketchHintKeyNavigation (mitcad#4771)
  // The sketch tool's cursor (mitcad#3): its icon, and whether it snaps.
  QString m_sketchToolIcon;
  bool m_sketchSnapping = false;
  bool m_sketchEditing = false; // the idle sketch pen (mitcad#3609)
  bool m_sketchPenPointer = false; // its preference (mitcad#3911, off since mitcad#4442)
  bool m_sketchPrecisionCross = false; // the tools' cross's preference (mitcad#4442)
  bool m_sketchConstruction = false; // its construction badge (mitcad#3652)
  // setBodies runs its list, and the list given while the event loop turned
  // inside it (mitcad#5372), drawn after it.
  bool m_drawingBodyList = false;
  std::optional<std::pair<std::vector<BodyDisplay>, BodiesUpdate>> m_bodiesWaiting;
  bool m_fitPending = false;
  // mitcad#1000: the pending fit is a new design's framing (frameNewDesign);
  // a fit was made (the start-up size then keeps it); the origin planes'
  // box (setOriginBox); a resize to log once the view rests.
  bool m_framingNewDesign = false;
  // The new design's framing logs where it looks (frameNewDesign).
  bool m_logNewDesignLook = false;
  bool m_fitMade = false;
  Bnd_Box m_originBox;
  // setOriginLook (mitcad#1748); the last "View origin planes: ..." line.
  bool m_originOnScreen = false;
  bool m_originCorner = false;
  // The construction planes and axes kept at a size on the screen
  // (mitcad#4634) as setDatums drew them: "<owner>|<occurrence>" to the
  // point they are scaled about.
  QHash<QString, gp_Pnt> m_screenDatums;
  QString m_loggedOriginSize;
  bool m_resizeToLog = false;
  // The view's sizes after a resize of the widget (mitcad#2422): to check
  // at the next frame drawn, then to log once the view rests
  // (logViewSizes), whether OCCT's size followed or not; also after the
  // view is shown again (its design's tab chosen, mitcad#2471).
  bool m_sizesToCheck = false;
  bool m_sizesToLog = false;
  void logViewSizes();
  // A window resized live (mitcad#2967, view/LiveResize.hpp): its size
  // steps, the samples the view draws with, the timer that ends it once the
  // size rests, and its summary until the frame after it is drawn.
  LiveResize m_liveResize;
  int m_configuredSamples = 4; // NbMsaaSamples outside a live resize
  // The view's samples (view/ViewportSamples.hpp): MITCAD_VIEWPORT_AA, else
  // Preferences' Anti-aliasing (mitcad#5002), whose Auto is four; none on
  // Windows with Intel's driver (mitcad#2874, mitcad#7299), whose GL_VENDOR and
  // GL_RENDERER `driverKnown` gives; logged with it, and again when the
  // choice changes (once for all windows).
  void applyViewportSamples(const QString& vendor, const QString& renderer, bool driverKnown);
  // The axes' letters (view/AxisLetters.hpp, mitcad#7300), chosen at the
  // first attach, before the first frame, for the driver: pictures on
  // Windows with Intel's OpenGL 4.3 driver, else OCCT's text.
  void applyAxisLetters();
  bool m_axisLetterPictures = false;
  // The resolution the scene is drawn at (viewportScale, mitcad#7624): the
  // view's own unless MITCAD_VIEWPORT_SCALE says less.
  void applyViewportScale();
  // Preferences' Anti-aliasing (setViewportAntialiasing), and the driver
  // the first attach named: its GL_VENDOR, GL_RENDERER and GL_MAX_SAMPLES
  // (0 until known).
  ViewportAntialiasing m_antialiasing = ViewportAntialiasing::Auto;
  QString m_glVendor;
  QString m_glRenderer;
  bool m_glDriverKnown = false;
  int m_maxSamples = 0;
  QTimer* m_liveResizeTimer = nullptr;
  std::optional<LiveResize::Summary> m_liveResizeDone;
  void endLiveResize();
  void cancelLiveResize();
  // A frame of the resize, `milliseconds` long, or the first after it,
  // which logs the resize ("View resize: …").
  void noteLiveResizeFrame(double milliseconds);
  // "View area x y w h": where the view is in its window, for UI tests
  // that click in it; after a resize and when the view is shown again.
  void logViewArea();
  FirstBodiesFit m_firstFit; // the design's first bodies fitted once (expectFirstBodies)
  bool m_documentVisible = true;
  bool m_directFrameQueued = false; // requestFrame() in an unexposed window
  bool m_painting = false;          // in paintGL()
  QString m_glVersion;              // GL_VERSION (glVersion())
  // Attaching OCCT to Qt's GL context (mitcad#2125): whether an attach has
  // succeeded, whether the last one failed (each frame tries again and
  // draws nothing meanwhile), and whether the failure was told (once, until
  // a frame is drawn again).
  bool m_glAttached = false;
  bool m_glAttachFailed = false;
  bool m_glFailureTold = false;
  // The top-level window of the last attach: with MITCAD_TEST_GL_FAILURE a
  // move to another window counts as Qt making its surface again.
  QPointer<QWidget> m_glAttachedTopLevel;
  // With MITCAD_TEST_GL_FAILURE a screen change of that window counts as
  // Qt making the surface again too (mitcad#2125, the TestDriver's
  // screen-change): the window watched and whether it changed screens
  // since the last attach.
  QPointer<QWindow> m_glTestScreenWindow;
  QMetaObject::Connection m_glTestScreenConnection;
  bool m_glTestScreenChanged = false;
  void watchGlTestScreen();
  QString attachGl();
  void reportGlFailure(const QString& reason);
  // A graphics driver reset (mitcad#3319): what found it (a reset status
  // of the driver's, Qt's context found lost, or MITCAD_TEST_GL_RESET),
  // empty when none is being recovered from; the lost context until Qt
  // destroys or makes it again (nothing is drawn in it meanwhile); and
  // whether OCCT's resources of the lost device were let go (in the
  // context they were made in, before the view attaches again).
  struct GlReset {
    QString reason;
    QPointer<QOpenGLContext> lost;
    bool released = false;
    // Found in the first frame after another view let go of its context
    // (mitcad#5171): the notice says that, not a driver restart.
    bool otherViewGone = false;
  };
  GlReset m_glReset;
  quint64 m_glResetGeneration = 0;   // the wait for a working context told once
  QString m_glTestResetHandled;      // the MITCAD_TEST_GL_RESET value acted on
  QOpenGLContext* m_glResetStatusContext = nullptr; // m_glResetStatus resolved in it
  QFunctionPointer m_glResetStatus = nullptr;       // glGetGraphicsResetStatus, if asked for
  // The context watched for Qt destroying it (glContextAboutToGo).
  QPointer<QOpenGLContext> m_glWatchedContext;
  QMetaObject::Connection m_glContextWatch;
  // Why a frame finds the view's context reset, empty when it is not;
  // `lost` tells a real reset from a simulated one.
  QString glResetFound(bool& lost);
  // The driver's reset status in the current context: GL_NO_ERROR where
  // no reset notification was asked for (the format on Windows only).
  unsigned int glResetStatus(QOpenGLContext& glContext);
  void noteGlReset(const QString& reason, QOpenGLContext* lost);
  // OCCT's resources let go in the view's OCCT context, made current, and
  // its structures computed again at the next redraw (OCCT's device-lost
  // path, OpenGl_GraphicDriver::ReleaseContext). False when that context
  // cannot be made current: nothing is let go then.
  bool releaseLostGl();
  // Within a frame (paintView): OCCT's resources let go, then the view
  // attached again through initializeGL()'s reconnect once its context
  // works.
  void rebuildAfterGlReset();
  void finishGlReset();
  void watchGlContext();
  void glContextAboutToGo(QOpenGLContext* glContext);
  bool viewContextWorks() const;
  // A graphics reset the view cannot recover from (mitcad#5587): OCCT's
  // resources of the lost device could not be let go, as OCCT's context
  // could not be made current. The view is lost until MitCad restarts:
  // the save-and-restart message once, the view hidden (the window drawn
  // without it, and Qt neither paints nor composes it), and from then on
  // nothing of the view reaches an OpenGL context again: no frame, no
  // attach, no release when Qt destroys the context, and its close lets go
  // of OCCT's resources without making the lost context current.
  void loseGlForGood(const QString& reason);
  void hideAfterGlLoss();
  bool m_glLostForGood = false;
  // Whether the context Qt gives the view is the lost one (the reset was
  // found in it, or Qt finds it no longer valid).
  bool viewContextLost() const;
  // Another 3D view let go of its OpenGL context (mitcad#5171, a design's
  // tab closed, a design moved to another window): every view shares its
  // OpenGL objects with it (Qt::AA_ShareOpenGLContexts). The view numbered
  // `gone` (m_viewNumber) told every other one through the views alive
  // (OcctViewer.cpp's liveViews). Each is drawn in full and its window
  // composed anew; its first frame after that reads its OpenGL state
  // (checkAfterOtherViewGone).
  void noteOtherViewGone(int gone);
  void tellOtherViewsGone();
  // In that first frame, after OCCT drew it: the state logged
  // (view/ViewGlState.hpp), and a state the view cannot draw with makes
  // it let go of OCCT's resources and attach again, as after a graphics
  // driver reset.
  void checkAfterOtherViewGone();
  // The OpenGL state the frame just drawn left, read in OCCT's context.
  ViewGlState readGlState(const occ::handle<OpenGl_Context>& gl) const;
  // The first frame after the view is shown (its design opened, its tab
  // chosen, mitcad#7300) is noted for a crash report before it is drawn and
  // logged after it: a crash in it names the view.
  bool m_firstShownFrame = true;
  void logFirstShownFrame();
  // This view's number in the run's log (1 for the first view made).
  int m_viewNumber = 0;
  // The number of the view that let go of its context since this view's
  // last drawn frame; 0 when none did.
  int m_otherViewGone = 0;
#ifdef MITCAD_OCCT_EGL
  // Qt on X11 with GLX (mitcad#2292, framework/GraphicsStart.hpp's
  // ViewEglContext): OCCT draws in the view's own EGL context into a
  // framebuffer of the view's, which paintGL() reads back and paints into
  // Qt's. Null where OCCT draws with Qt's own EGL context.
  struct ViewEgl;
  std::unique_ptr<ViewEgl> m_viewEgl;
  // Makes the view's own context once Qt's is found not to be EGL; why it
  // cannot, empty when it can (or is not needed).
  QString prepareViewEgl();
  // Binds the view's framebuffer at the view's size in pixels, made or
  // resized first, in OCCT's context (the view's own one current), and
  // sets the viewport to its size (mitcad#2422).
  bool bindViewEglFramebuffer(const occ::handle<OpenGl_Context>& gl);
  // The framebuffer's pixels, read in the view's own context, kept for
  // takeViewEglFrame().
  void readViewEglFrame(const occ::handle<OpenGl_Context>& gl);
  // The pixels read last into the frame paintGL() paints, with Qt's
  // context current again (mitcad#3343): changing that image releases the
  // texture Qt's paint engine keeps of it, which Qt deletes at once only
  // in its own context.
  void takeViewEglFrame();
#endif
  // The frame as OCCT draws it (paintGL() without the view's own context).
  void paintView();
  // OCCT's context current while it lives (mitcad#2292): nothing to do
  // where OCCT draws with Qt's context; the view's own EGL context where
  // Qt runs on GLX, Qt's context released first (libglvnd makes no EGL
  // context current while a GLX one is) and made current again after, with
  // the framebuffer it had bound. Nested ones do nothing.
  class ViewGlCurrent {
  public:
    explicit ViewGlCurrent(OcctViewer& viewer);
    ~ViewGlCurrent();
    ViewGlCurrent(const ViewGlCurrent&) = delete;
    ViewGlCurrent& operator=(const ViewGlCurrent&) = delete;
    // False when the view's own context could not be made current.
    bool ok() const { return m_ok; }

  private:
    OcctViewer* m_viewer = nullptr; // set when it made the view's own context current
    QOpenGLContext* m_qtContext = nullptr;
    QSurface* m_qtSurface = nullptr;
    int m_qtFramebuffer = 0;
    // The painted frame's QImage::cacheKey() as the view's context was made
    // current: it must not change before Qt's is again (mitcad#3343).
    qint64 m_frameKey = 0;
    bool m_ok = true;
  };
  // How the window shows the view (mitcad#2031): the first frame after an
  // attach logs "View composition: ..." (logComposition), what a Wayland
  // session's report needs when the widgets over the view do not show.
  bool m_compositionPending = false;
  void logComposition();
  // Qt's viewport set to its framebuffer's size before OCCT wraps it, where
  // a fractional display scale left it a pixel short (mitcad#2975,
  // view/ViewViewport.hpp). The framebuffer's size is read again only when
  // Qt's framebuffer or viewport changes; each new pair of sizes is logged
  // once.
  void fitQtViewport();
  struct ViewportFit {
    int framebuffer = -1; // Qt's framebuffer object the sizes were read for
    QSize viewport;       // Qt's viewport then
    QSize fitted;         // the size set, empty when Qt's was kept
    QSize logged;         // Qt's viewport of the last line logged
  };
  ViewportFit m_viewportFit;
#ifdef _WIN32
  // Windows (mitcad#3418, GitHub mitcad/Mitcad#1113: a crash in Qt's
  // framebuffer lookup during the first show, a blank window). After each
  // attach Qt's context must be current on the thread as WGL sees it: a
  // wglMakeCurrent that fails inside OCCT leaves the thread without any
  // context while Qt still counts its own as current, and Qt makes the
  // view's framebuffer right after the attach. Made current again where it
  // is not; empty, else the reason it could not be.
  QString restoreQtGlContext();
  // Before the first frame after an attach or a resize: OCCT must draw into
  // the framebuffer Qt made for the view, bound and complete. Where Qt
  // could not make it, OCCT would draw into the hidden surface's own
  // framebuffer, which never reaches the window. Empty, else the reason.
  QString qtFramebufferProblem();
  bool m_qtFramebufferToCheck = false;
#endif
  // The left press that starts a pick, and whether its release was a drag.
  QPointF m_pressPosition;
  // Where the last click was released, and whether it picked nothing
  // (takeRefusedClick); accepts() skips the finer test while
  // m_untestedPicks is set.
  QPointF m_clickPosition;
  bool m_clickPickedNothing = false;
  // The left press was a double click's second press (MouseButtonDblClick),
  // and so was the last click's (clickWasDoubleClick).
  bool m_pressDoubleClick = false;
  bool m_clickDoubleClick = false;
  // The last click's number (clickedAt, picked).
  quint64 m_clickSerial = 0;
  // The number of the last click that was a double click's second one
  // (clickWasDoubleClick(click)); 0 when none.
  quint64 m_doubleClickSerial = 0;
  // The clicks a job's suspended picking left without their picks
  // (dropSuspendedClicks, mitcad#3827), the first made first: where each
  // was, its keys and number, and the view it was made in.
  struct SuspendedClick {
    QPointF position;
    Qt::KeyboardModifiers modifiers;
    quint64 click = 0;
    gp_Pnt eye;
    gp_Pnt center;
    double scale = 0.0;
    QSize size;
  };
  std::vector<SuspendedClick> m_suspendedClicks;
  bool m_keepsBusyClicks = false;
  bool m_keepsLastClickOnly = false; // setKeepsBusyClicks' onlyLast
  void takeSuspendedClick();
  // The number of the last click that named its item (clickItem: a pick
  // list's chosen row; clickNamedItem), 0 before any.
  quint64 m_namedClick = 0;
  // Diagnostic probes must not replace detection before queued pointer
  // input (especially release -> selection) has reached FlushViewEvents.
  bool m_pointerInputPending = false;
  bool m_untestedPicks = false;
  // While pickPoints() tries its points (the view, the filter and the
  // input stand still): what accepts() found of each owner it was asked
  // about, so that the hundreds of a toothed part's items under each point
  // are tested once (mitcad#697).
  enum class OwnerTest { Refused, Accepted, Tested };
  mutable std::map<const SelectMgr_EntityOwner*, std::pair<OwnerTest, SelectKind>>* m_ownerTests = nullptr;
  // While pickPoints() decides one pixel (mitcad#5772): what accepts() said
  // of each owner under it. The filter asks about the owners in turn, the
  // pick place asks again about the one taken, and a face, a plane or a
  // body asks about every edge under the pixel (a click within an edge's
  // reach picks the edge); an edge whose test asks which part of it was
  // hit (visible or behind a face) was tested afresh each time, a line of
  // sight through every body behind the pixel. The hover's and a click's
  // pick, itemAt() and itemsAt() keep it for their pixel too (mitcad#5721).
  mutable std::map<const SelectMgr_EntityOwner*, bool>* m_pixelAccepts = nullptr;
  struct PixelAccepts; // sets it for one pixel, and what was set back after
  // While a search's view picks go on (mitcad#5772): its cost, which the
  // selector's own picks and the edges' sight tests add to.
  mutable PickPointsCost* m_searchCost = nullptr;
  // While refusedPickPoints() searches twice in a view that stands still
  // (mitcad#5772): the owners the selector found under each device pixel,
  // in its order, so that the second search tries again without picking.
  std::map<std::pair<int, int>, std::vector<occ::handle<SelectMgr_EntityOwner>>>* m_pixelOwners = nullptr;
  PickPointsCost m_pickPointsCost; // the last pickPoints()'s (mitcad#5736)
  Qt::KeyboardModifiers m_pressModifiers;
  bool m_windowPick = false;
  bool m_cubeClick = false;
  bool m_cubePress = false; // the left button went down on the cube
  QPointF m_rightPressPosition;
  bool m_orbitKey = false; // F4 held (MiddlePanF4: the left button orbits)
  // Roll near the edge (mitcad#5006): whether the last gesture OCCT got
  // began with a mouse press in the view (a button, F4, the left and the
  // right button, a pointer move gesture), not on the orientation cube nor
  // by a trackpad scroll; and, while an orbit that began in the band rolls,
  // the pointer's last position (device pixels) its next step sweeps from.
  bool m_edgeRollSource = false;
  std::optional<QPointF> m_edgeRoll;
  // The orbit style (mitcad#5956): whether the last gesture OCCT got began
  // on the orientation cube, whose drag keeps OCCT's orbit; and, while an
  // orbit of a style MitCad turns itself is under way, its center and the
  // pointer's last position (device pixels) its next step turns from.
  bool m_cubeOrbitSource = false;
  gp_Pnt m_styledOrbitCenter;
  std::optional<QPointF> m_styledOrbitFrom;
  // The keys of the press that put the first mouse button down on the view,
  // until all are up (mitcad#1571): a key pressed or released meanwhile does
  // not change what the press is.
  std::optional<Qt::KeyboardModifiers> m_buttonKeys;
  // Dragging components (mitcad#55): the body pressed on, where, and
  // whether the pointer has moved far enough to drag.
  OccurrenceDrag m_occurrenceDrag;
  // A command's drag on a plane of its own (mitcad#3997, setPlaneDrag).
  PlaneDrag m_planeDrag;
  const QObject* m_planeDragOwner = nullptr;
  bool m_planeDragHeld = false;      // its press taken, not let go
  bool m_planeDragMoving = false;    // moved past the click distance
  bool m_planeDragCancelled = false; // Escape: the rest of the press is swallowed
  void endPlaneDrag(bool tellOwner);
  void cancelPlaneDrag(const char* how);
  std::optional<SelectionItem> m_dragItem;
  gp_Pnt m_dragGrab;
  bool m_dragging = false;
  bool m_dragRefused = false; // the press is neither a drag nor a window selection
  bool m_dragCursor = false;
  HandCursor m_handCursor = HandCursor::None;
  bool m_highContrastPointer = false; // mitcad#3368
  // What the scrolling of a trackpad does until it pauses; a pan or an orbit
  // is a drag of the left button that is passed to the view in steps, so
  // that it goes the way of a mouse drag (m_scrollPoint: device pixels).
  enum class ScrollMode { None, Pan, Orbit, Zoom };
  ScrollMode m_scrollMode = ScrollMode::None;
  bool m_scrollDragging = false;
  // A step of a scroll's pan, orbit or zoom at `position` (logical pixels),
  // `delta` pixels with the speed applied, the drag let up with `ends`:
  // the two-finger scroll's and the three-finger slide's (mitcad#3398).
  void scrollStep(ScrollMode mode, const QPointF& position, const QPointF& delta, bool ends);
  // A three-finger slide's steps go to the scroll's drag (mitcad#3398),
  // until its gesture ends or its fingers pause.
  bool m_threeFingerSlide = false;
#ifdef Q_OS_MACOS
  const QPointingDevice* m_macTrackpadDevice = nullptr;
  QPointF m_macTrackpadStartAt;
  ThreeFingerTracker m_macThreeFingerTracker;
#endif
  // A scroll's pan or orbit refused because a mouse button was held on the
  // view (mitcad#1572): the rest of that scroll stays refused, until a new
  // one begins, it ends or it pauses.
  bool m_scrollRefused = false;
  QPointF m_scrollPoint;
  // Where a trackpad orbit's scroll has got to (device pixels): the drag
  // (m_scrollPoint) glides there (stepScrollGlide); a pan's is the drag's.
  QPointF m_scrollTarget;
  QElapsedTimer m_scrollGlideClock;
  // Where the cursor was as the scroll's drag began, and where and when the
  // last trackpad orbit ended: an orbit taken up there soon after turns
  // about the last one's point (m_scrollKeepsPivot, GravityPoint).
  QPointF m_scrollStartAt;
  QPointF m_scrollOrbitEndAt;
  QElapsedTimer m_scrollOrbitEnded;
  bool m_scrollKeepsPivot = false;
  // The times of the last scroll event and of the last orbit's last one
  // (QInputEvent::timestamp, ms): a momentum begun as a new scroll.
  quint64 m_scrollStamp = 0;
  quint64 m_scrollOrbitEndStamp = 0;
  // A pan's or orbit's scroll steps (points, before the speed), logged as
  // it ends: how fine the system's steps are.
  int m_scrollSteps = 0;
  double m_scrollStepMin = 0.0;
  double m_scrollStepMax = 0.0;
  QTimer* m_scrollTimer = nullptr;
  // The pointer move gesture under way (mitcad#2784): its action, the keys
  // that began it and where it has got to (device pixels).
  struct PointerMoveGesture {
    NavigationAction action = NavigationAction::None;
    Qt::KeyboardModifiers keys;
    QPointF point;
    int steps = 0;
  };
  std::optional<PointerMoveGesture> m_pointerMove;

  // Display settings (U5).
  VisualStyle m_visualStyle = VisualStyle::ShadedVisibleEdges;
  bool m_componentColors = false;
  NavigationSettings m_navigation;
  QPointF m_panRemainder;
  bool m_pointerMoving = false; // in UpdateMousePosition: a drag zoom's step
  bool m_f4Press = false;
  // A middle-button double-click shows the home view (mitcad#2663,
  // view/MiddleHomeClick.hpp); passHeldMiddlePress gives the view the held
  // press when it turns out to be a drag.
  MiddleHomeClick m_middleHome;
  void passHeldMiddlePress(Qt::KeyboardModifiers keys);
  // The middle and the right button together (mitcad#3138,
  // view/MiddleRightChord.hpp): followed only while the navigation binds
  // one of their rows (m_middleRightBound), so that elsewhere a right click
  // with the middle held opens the menu as before.
  MiddleRightChord m_middleRight;
  bool m_middleRightBound = false;
  // The left and the right button together (mitcad#3864,
  // view/LeftRightChord.hpp): followed only while the navigation binds its
  // row (m_leftRightBound), so that elsewhere both buttons behave as they
  // did. leftRightAllowed: whether a press may start it now;
  // startLeftRightChord ends what the first button began, without its
  // click, window, drag, gesture or menu, and starts the drag;
  // leftRightChordMove drives it (true: the move was the gesture's);
  // endLeftRightChord ends its drag, `how` for the log.
  LeftRightChord m_leftRight;
  bool m_leftRightBound = false;
  bool leftRightAllowed(const QPointF& position);
  void startLeftRightChord(const QMouseEvent* event);
  bool leftRightChordMove(const QMouseEvent* event);
  void endLeftRightChord(const QMouseEvent* event, const char* how);
  // Mouse gestures (mitcad#3225): the right drag followed from its press
  // (the view gets every event as before; nothing is bound to the
  // gesture's drag), the guide drawn while it is dragged, and what tells
  // the commands. pressMouseGesture arms it, moveMouseGesture shows the
  // guide, releaseMouseGesture emits the command, cancelMouseGesture
  // (Escape, another button, a cancelled interaction) ends it with none.
  MouseGestureTracker m_gesture;
  MouseGestureGuide* m_gestureGuide = nullptr;
  MouseGestureHooks m_gestureHooks;
  void pressMouseGesture(const QMouseEvent* event, Qt::KeyboardModifiers keys);
  void moveMouseGesture(const QMouseEvent* event);
  bool releaseMouseGesture(const QMouseEvent* event); // true: the release ended a gesture's drag
  void cancelMouseGesture(const char* why);
  void showMouseGestureGuide();
  // The tap's row is bound: only then does a middle drag after a tap take
  // its own flag (viewFlags); else it stays the middle button's drag.
  bool m_middleTapBound = false;
  // A still click of the middle button alone, for a named preset's action
  // (mitcad#3138, navigationMiddleClick): where it was pressed, while it may
  // still be a click; middleClicked does the action as it is released.
  std::optional<QPointF> m_middleClickAt;
  void middleClicked(const QPointF& position);
  // Whether the last still middle click hit the model, taken by
  // middleClicked before its action moved the camera (mitcad#3397): a
  // double-click it begins fits everything in the CA preset when it was
  // empty space (navigationMiddleDoubleClickFitsOnEmpty). Cleared by every
  // other middle press, a double-click's release and a cut-off input.
  std::optional<bool> m_middleClickOnModel;
  // Middle click accepts (mitcad#4136): the window's hook, and whether the
  // last still middle click was taken as OK, so that a double-click it
  // begins does nothing more. Cleared by every other middle press and the
  // double-click's release; a cut-off input keeps it, as the OK it gave
  // may cut off the view's input before the second click comes.
  std::function<bool()> m_middleClickAccepts;
  bool m_middleClickAccepted = false;
  // Select Parent and Select Child by the wheel (mitcad#5212,
  // setSelectionStepWheel): the window's hooks and the notches counted.
  std::function<bool()> m_selectionStepAvailable;
  std::function<void(int)> m_selectionStep;
  SelectionStepNotches m_selectionStepNotches;
  // Whether a still middle click is the window's OK now (the preference
  // on and the hook taking it).
  bool middleClickIsOk() const {
    return m_navigation.middleClickAccepts && m_middleClickAccepts && m_middleClickAccepts();
  }
  // An orbit goes on past the edge of the screen, on the screen it began.
  OrbitWrap m_orbitWrap;
  QPointer<QScreen> m_orbitScreen;
  // A drag on the orientation cube hides the pointer and puts it back at
  // the press at the release (mitcad#4234): whether the override cursor is
  // set, and the press's global position and screen.
  bool m_cubeDragHidden = false;
  QPoint m_cubeDragPress;
  QPointer<QScreen> m_cubeDragScreen;
  Graphic3d_ZLayerId m_hiddenLayer = Graphic3d_ZLayerId_UNKNOWN;
  Graphic3d_ZLayerId m_edgeLayer = Graphic3d_ZLayerId_UNKNOWN;
  Graphic3d_ZLayerId m_curveLayer = Graphic3d_ZLayerId_UNKNOWN; // construction curves (mitcad#8053)
  // A body's edges against the other bodies' faces (mitcad#5232,
  // view/BodyStencil.hpp): the frame the bodies' faces and edges in sight
  // take part in, its finisher (last in the visible edges' layer), and
  // whether their structures are to be named again (markBodyStencil) before
  // the next frame.
  std::shared_ptr<BodyStencilFrame> m_bodyStencil;
  occ::handle<AIS_InteractiveObject> m_bodyStencilFinisher;
  bool m_bodyStencilDirty = true;
  void markBodyStencil();
  // Ground shadows and Ambient occlusion (mitcad#8209, view/ShadingEffects.hpp):
  // what draws the shadow, in the layout grid's layer, and the pictures under
  // way that show neither: a CAM setup's for its sheet, a study's for its
  // report, a library part's preview.
  occ::handle<AIS_InteractiveObject> m_groundShadow;
  int m_withoutShadingEffects = 0;
  void updateShadingEffects();
  struct WithoutShadingEffects {
    explicit WithoutShadingEffects(OcctViewer& of) : viewer(of) {
      ++viewer.m_withoutShadingEffects;
      viewer.updateShadingEffects();
    }
    WithoutShadingEffects(const WithoutShadingEffects&) = delete;
    WithoutShadingEffects& operator=(const WithoutShadingEffects&) = delete;
    ~WithoutShadingEffects() {
      --viewer.m_withoutShadingEffects;
      viewer.updateShadingEffects();
    }
    OcctViewer& viewer;
  };
  // Each body's number in that frame, by its key in m_bodies, and the one
  // of a body's item (a face, an edge, the body itself), none when it takes
  // no part; the item under the pointer named for the view's own hover
  // before each frame (mitcad#7106), and the owner it was last named for.
  std::map<std::string, std::uint8_t> m_bodyNumbers;
  std::optional<std::uint8_t> bodyNumberOf(const std::string& uid, const std::string& occurrence) const;
  void markHoveredItem();
  const void* m_markedHover = nullptr;
  // What lies on no body (mitcad#7107): the sketches' curves and regions,
  // datums, previews, a drag's stand-in and the highlights of these, named
  // before the next frame, so that the bodies' faces hide them by their own
  // depth (BodyStencilPart::Role::Free). Again after each change of the
  // scene; the regions, thousands in a dense drawing, only when they or
  // whether any body takes part changed. The groups of their fills, by what
  // they are of: the regions of a sketch and their highlights are one.
  bool m_freeStencilDirty = true;
  bool m_profileStencilDirty = true;
  bool m_freeOverBodies = false;
  std::unordered_map<std::string, int> m_freeGroups;
  void markFreeStructures();
  // The highlights among them: the group its faces' fill is in (empty: no
  // fill, lines only) and how far those may lie from a body's mesh of the
  // same surface.
  struct FreeHighlight {
    occ::handle<AIS_Shape> object;
    std::string group;
    double meshDeviation = 0.0;
  };
  std::vector<FreeHighlight> m_freeHighlights;
  // That of the preview's faces, found when it is displayed.
  double m_previewDeviation = 0.0;
  // The sample body of prepareBodyLook() until its frame is drawn, and
  // whether the look is made, or needs no preparing, already.
  std::optional<BodyEntry> m_bodyLook;
  bool m_bodyLookPrepared = false;
  void endBodyLook();
  // Highlights drawn as objects of their own on a body (mitcad#5399,
  // drawHighlight): their lines take part in the frame by their body's
  // number in the immediate layers (BodyStencilFrame::beginHighlights),
  // named with the bodies by markBodyStencil; the highlights' finisher,
  // last in the top layer while any takes part, and whether the frame
  // keeps its depth for them.
  struct StencilHighlight {
    occ::handle<AIS_Shape> object;
    std::string body; // its body's key in m_bodies; empty: on several (a fill alone takes part)
    double lineWidth = 1.0; // its edge's or its faces' boundaries' line, device pixels
    // Its faces' fill (mitcad#7104): an object of its own in the fills'
    // layer (m_selectionFillLayer), or `object`'s own faces (a timeline
    // hover's); the fill's polygon offset.
    occ::handle<AIS_Shape> fill;
    bool fillsFaces = false;
    Graphic3d_PolygonOffset fillOffset;
  };
  std::vector<StencilHighlight> m_stencilHighlights;
  occ::handle<AIS_InteractiveObject> m_highlightStencilFinisher;
  bool m_highlightStencilKept = false;
  double m_highlightStencilWidth = 1.0;
  QString m_loggedStencilHighlights;
  // The last "View hover faces in sight" line (mitcad#5486).
  QString m_loggedHoverFaces;
  // The key in m_bodies of the body a highlight lies on: a face's, an
  // edge's, a vertex's or a whole body's, or the one body all of a
  // feature's faces are on; empty for anything else.
  std::string highlightBody(const HighlightDisplay& highlight) const;
  // Sketch entities' halos, just before the top layer (mitcad#302).
  Graphic3d_ZLayerId m_sketchHaloLayer = Graphic3d_ZLayerId_UNKNOWN;
  // Sketch points and their selection highlights, just after the top layer
  // that holds the curves and their highlights (mitcad#897), with the
  // points' own hover style in it.
  Graphic3d_ZLayerId m_sketchPointLayer = Graphic3d_ZLayerId_UNKNOWN;
  // The edited sketch's faint copies through the bodies, just after the
  // points' layer (mitcad#1762).
  Graphic3d_ZLayerId m_sketchThroughLayer = Graphic3d_ZLayerId_UNKNOWN;
  Graphic3d_ZLayerId m_selectionThroughLayer = Graphic3d_ZLayerId_UNKNOWN; // mitcad#1956
  // A whole body's, over the selection's fills, not immediate (mitcad#6488).
  Graphic3d_ZLayerId m_selectionThroughFillLayer = Graphic3d_ZLayerId_UNKNOWN;
  occ::handle<Prs3d_Drawer> m_sketchPointHover;
  // Image references drawn through the bodies, just before the halos
  // (mitcad#782).
  Graphic3d_ZLayerId m_imageLayer = Graphic3d_ZLayerId_UNKNOWN;
  // The sketch regions on offer while an input takes profiles, drawn
  // through the bodies just after the images (mitcad#1222), with their
  // own hover style in it.
  Graphic3d_ZLayerId m_profileLayer = Graphic3d_ZLayerId_UNKNOWN;
  occ::handle<Prs3d_Drawer> m_profileHover;
  // A feature's input lines where they were (mitcad#957), after the top
  // layer and the points' layer: their dashed copy drawn through the
  // solids, writing no depth, then the line in sight against the scene's
  // depth, which covers the copy, so that only the hidden parts show
  // dashed, over the model's own edges.
  Graphic3d_ZLayerId m_inputLineLayer = Graphic3d_ZLayerId_UNKNOWN;
  Graphic3d_ZLayerId m_inputLineSightLayer = Graphic3d_ZLayerId_UNKNOWN;
  std::vector<occ::handle<AIS_Shape>> m_sectionCaps;
  std::vector<occ::handle<AIS_Shape>> m_sectionHatches;
  QStringList m_sectionLook;      // per cap group: colour, hatch colour, direction, lines
  QString m_loggedSectionLook;
  void logSectionCaps();
  // setThreads: the rings a section clips, and those of bodies it leaves
  // whole or that are drawn elsewhere (PlacedThreadRings::whole).
  occ::handle<AIS_InteractiveObject> m_threads;
  occ::handle<AIS_InteractiveObject> m_wholeThreads;
  // Gives m_threads the plane of the section shown, its stand-in's while
  // there is one, or none (mitcad#8186); its rings are not made again.
  void clipThreads();
  QString m_loggedThreadClip = QStringLiteral("none"); // as last logged
  occ::handle<AIS_Shape> m_flatForms; // setFlatForms (mitcad#3265)
  // Print Analysis' triangles, and its marker, label and legend over the
  // view (setPrintOverlay, mitcad#620).
  occ::handle<AIS_InteractiveObject> m_printTriangles;
  // A shown Draft Analysis' bodies, and how its classes are drawn with them
  // (mitcad#6673): followed as the bodies and the visual style change
  // (sceneChanged).
  QStringList m_draftBodies;
  QString m_draftLook;
  void followDraftBodies();
  // Whether a selection's highlight lies on them: outlined only, as its
  // fill would tint the classes' colors.
  bool onDraftClasses(const HighlightDisplay& highlight) const;
  // How much of the directional lights the classes reflect, so that the
  // brightest place shows the class' own color (applyLights).
  static double draftReflectance(double brightest);
  double m_draftReflectance = 0.0;
  // The narrow gaps between bodies over everything (mitcad#1519).
  occ::handle<AIS_InteractiveObject> m_printGaps;
  // Their color's role: a Minimum Distance's line (mitcad#2519) is drawn
  // in PreviewTarget, closer than its clearance in Interference.
  ColorRole m_printGapRole = ColorRole::PrintGap;
  // Point Cloud Deviation's coloured points (mitcad#2240), with their
  // places (3 numbers each) and distances for the hover's words
  // (deviationToolTip, view/PrintOverlay.cpp).
  occ::handle<AIS_InteractiveObject> m_deviationPoints;
  std::vector<float> m_deviationPlaces;
  std::vector<float> m_deviationDistances;
  bool deviationToolTip(const QPoint& at, const QPoint& global);
  // Thickness Analysis' colored pieces (9 numbers each) and their walls
  // (mitcad#2639), for the hover's words (thicknessToolTip,
  // view/PrintOverlay.cpp).
  std::vector<float> m_thicknessPieces;
  std::vector<float> m_thicknessWalls;
  bool thicknessToolTip(const QPoint& at, const QPoint& global);
  // A shown Symmetry Check (mitcad#3867): its classes' triangles (9
  // numbers each: symmetric, asymmetric, unique) for the hover's words
  // (symmetryToolTip, view/PrintOverlay.cpp), and whether the overlay's
  // three classes are its, recolored in its roles (recolorPrintOverlay).
  std::array<std::vector<float>, 3> m_symmetryClasses;
  bool m_printSymmetry = false;
  bool m_printAccessibility = false; // an Accessibility Analysis' (mitcad#6673)
  bool symmetryToolTip(const QPoint& at, const QPoint& global);
  // The design's length unit the two hovers' words are in (mitcad#3449,
  // PrintOverlay::unit); empty: mm.
  QString m_printUnit;
  // Surface quality analyses (mitcad#2517, view/PrintOverlay.cpp): a
  // Curvature Map's colored triangles, an Isocurve Analysis' curves and an
  // Environment Map's mirrored faces, those in a layer of their own (made
  // the first time one is shown), the only one that takes the view's
  // environment texture (setEnvironmentMap).
  occ::handle<AIS_InteractiveObject> m_surfaceShading;
  occ::handle<AIS_InteractiveObject> m_surfaceLines;
  occ::handle<AIS_InteractiveObject> m_surfaceMirror;
  Graphic3d_ZLayerId m_environmentLayer = Graphic3d_ZLayerId_UNKNOWN;
  void setEnvironmentMap(const PrintOverlay& overlay);
  // Filament changes' print colours and rings (setFilamentChangeOverlay,
  // mitcad#1643).
  occ::handle<AIS_InteractiveObject> m_filamentBands;
  occ::handle<AIS_InteractiveObject> m_filamentRings;
  QString m_loggedFilamentOverlay = QStringLiteral("Filament change overlay: none");
  // An explode view's trail lines (setExplodeTrails, mitcad#2113).
  occ::handle<AIS_InteractiveObject> m_explodeTrails;
  QString m_loggedExplodeTrails = QStringLiteral("Explode trails: none");
  // CAM toolpaths and Simulate's tool (setCamToolpaths, mitcad#1013):
  // the lines, drawn again only when they change, and what moves with the
  // tool (its lines, its point, a lathe's parts), every frame (S4d).
  occ::handle<AIS_InteractiveObject> m_camToolpaths;
  occ::handle<AIS_InteractiveObject> m_camToolpathTool;
  void showCamToolpathPart(occ::handle<AIS_InteractiveObject>& object, cam::ToolpathScene part);
  QString m_loggedCamToolpaths = QStringLiteral("CAM toolpath overlay: none");
  // Simulate's stock (setCamStock, mitcad#1013).
  cam::StockLook m_camStockLook; // aluminium
  // One object per tile (setCamStockTiles); null for an empty tile.
  std::vector<occ::handle<AIS_InteractiveObject>> m_camStockTiles;
  // Each tile's vertices and triangles, and whether it is shaded by the
  // material left, for the log.
  struct CamStockTileSize {
    int vertices = 0;
    int triangles = 0;
    bool remaining = false;
    bool compared = false; // S6
  };
  std::vector<CamStockTileSize> m_camStockTileSizes;
  bool camStockShown() const;
  void showCamStockTile(std::size_t tile, const cam::StockMesh& mesh);
  void camStockChanged();
  QString m_loggedCamStock = QStringLiteral("CAM stock overlay: none");
  // Simulate's tool as solids (setCamToolSolid, S4a).
  occ::handle<AIS_InteractiveObject> m_camToolSolid;
  // The machine's table (setCamTable, FX1).
  occ::handle<AIS_InteractiveObject> m_camTable;
  // The fixtures (setCamFixtures, FX2).
  occ::handle<AIS_InteractiveObject> m_camFixtures;
  QString m_loggedCamToolSolid = QStringLiteral("CAM tool solid overlay: none");
  // The uncut stock (setCamUncutStock, mitcad#2552): its object, its log
  // line without the state, the line logged last; recolored for the
  // background's tone; logged again when Simulate's stock sets it aside or
  // gives it back.
  occ::handle<AIS_InteractiveObject> m_camUncutStock;
  QString m_camUncutStockText = QStringLiteral("CAM uncut stock: none");
  QString m_loggedCamUncutStock = QStringLiteral("CAM uncut stock: none");
  void recolorCamUncutStock();
  void logCamUncutStock();
  // Simulate's section (setCamSection, I8): the view's clip plane and the
  // cut face.
  occ::handle<Graphic3d_ClipPlane> m_camSectionClip;
  occ::handle<AIS_InteractiveObject> m_camSectionFace;
  QString m_loggedCamSection = QStringLiteral("CAM section face: none");
  // What the section never cuts: the tool, the toolpaths, the work
  // zeros, the face (an empty list of planes of its own, put over the
  // view's).
  static void keepUncut(const occ::handle<AIS_InteractiveObject>& object);
  // The work zeros' arrows (setCamWorkZeros).
  // In a layer of their own after the topmost one (mitcad#2762).
  std::vector<occ::handle<AIS_InteractiveObject>> m_camWorkZeros;
  QString m_loggedCamWorkZeros = QStringLiteral("CAM work zeros: none");
  Graphic3d_ZLayerId m_camWorkZeroLayer = Graphic3d_ZLayerId_UNKNOWN;
  // Simulation results (setSimulationResults, mitcad#1335).
  occ::handle<AIS_InteractiveObject> m_simulationResults;
  QString m_loggedSimulationResults = QStringLiteral("Simulation results overlay: none");
  // A flow study's arrows, lines and marks (setFlowScene, mitcad#6074).
  occ::handle<AIS_InteractiveObject> m_flowScene;
  QString m_loggedFlowScene = QStringLiteral("Simulation scene: none");
  // Its arrowheads, and the camera they were placed for (placeFlowHeads).
  occ::handle<AIS_InteractiveObject> m_flowRest;
  QString m_flowRestFor;
  QString m_loggedFlowHeads = QStringLiteral("Simulation arrowheads: none");
  // The results markers last logged (mitcad#3352).
  QString m_loggedSimulationMarkers = QStringLiteral("Simulation markers: none");
  // Its legend card (a SimulationLegend of view/SimulationResultsOverlay.cpp,
  // a child of the view).
  QObject* m_simulationLegend = nullptr;
  // The labels of the results, a flow study's scene and the glyphs (a child
  // of the view, made with the first; mitcad#6074).
  ViewLabels* m_simulationLabels = nullptr;
  ViewLabels& simulationLabels();
  // The reading under the pointer (setSimulationReader; a child of the view),
  // the line of sight through a place of the view, and the reading taken away
  // when other results are shown.
  QObject* m_simulationReading = nullptr;
  std::optional<simulate::ReadingLine> simulationReadingLine(const QPointF& position) const;
  void dropSimulationReading();
  // The planes that keep a flow's lines, vortices and dots from showing
  // under the see-through cards at the top and the bottom of the view
  // (mitcad#6074, view/FlowSceneOverlay.cpp): an object gets them with
  // showUnderNoCards, and each frame puts them where its camera sees the
  // cards' edges, or, `on` false, takes them out for a picture of the view.
  std::array<occ::handle<Graphic3d_ClipPlane>, 2> m_flowClips;
  void showUnderNoCards(const occ::handle<AIS_InteractiveObject>& object);
  void clipFlowPictures(bool on);
  // A study's glyphs (setSimulationGlyphs, mitcad#3881): drawn while no
  // results are; the probes and the section last logged.
  occ::handle<AIS_InteractiveObject> m_simulationGlyphs;
  // The set drawn and whether it stands over results; the supports and
  // loads the results bring (mitcad#6728), drawn over them in a layer of
  // their own after the topmost one; and Preferences' Simulation Glyphs.
  simulate::GlyphSet m_simulationGlyphSet;
  bool m_simulationGlyphsOver = false;
  occ::handle<AIS_InteractiveObject> m_simulationResultGlyphs;
  simulate::GlyphSet m_simulationResultGlyphSet;
  Graphic3d_ZLayerId m_simulationGlyphLayer = Graphic3d_ZLayerId_UNKNOWN;
  bool m_simulationGlyphsShaded = false;
  // The study's glyphs shown, or hidden under results (`alone`: none are
  // shown), and the results' own drawn.
  void showSimulationGlyphs(bool alone);
  void drawSimulationResultGlyphs();
  QString m_loggedSimulationGlyphs = QStringLiteral("Simulation glyphs: none");
  QString m_loggedSimulationProbes = QStringLiteral("Simulation probes: none");
  QString m_loggedSimulationSection = QStringLiteral("Simulation section: none");
  // The results viewer's options logged last (mitcad#5178).
  QString m_loggedSimulationOptions = QStringLiteral("Simulation view options: none");
  // An airflow's vortices and moving dots (setAirflowPicture, mitcad#6076).
  occ::handle<AIS_InteractiveObject> m_airflowVortices;
  occ::handle<AIS_InteractiveObject> m_airflowDots;
  int m_airflowDotPictures = 0; // given since the whole scene was drawn for them
  QString m_loggedAirflowPicture = QStringLiteral("Simulation airflow picture: none");
  // The orientation cube's layer (mitcad#5368): the topmost layer's
  // settings with the cube's own lights (m_cubeLights), right after the
  // topmost layer, before the work zeros'.
  Graphic3d_ZLayerId m_cubeLayer = Graphic3d_ZLayerId_UNKNOWN;
  // The build volume's lines and the boxes of bodies outside it
  // (setBuildVolume, mitcad#640).
  occ::handle<AIS_Shape> m_buildFrame;
  occ::handle<AIS_Shape> m_buildOutside;
  // A print plate's bed and its bodies in place beside the design
  // (setPlateView, mitcad#1050).
  occ::handle<AIS_Shape> m_plateBed;
  occ::handle<AIS_Shape> m_plateBodies;
  PrintOverlayLabels* m_printLabels = nullptr;
  // The overlay's categories in their roles for the background's tone
  // (mitcad#1041), after the background turned light or dark.
  void recolorPrintOverlay();
  QString m_loggedPrintOverlay = QStringLiteral("Print overlay: none");
  // Measurement objects (setMeasurements, mitcad#649).
  std::vector<MeasurementDisplay> m_measurements;
  std::vector<MeasurementDisplay> m_measurementPreview; // mitcad#1097
  QString m_loggedMeasurementPreview = QStringLiteral("Annotation preview drawn: none");
  MeasurementOverlay* m_measurementOverlay = nullptr;
  MeasureReadoutOverlay* m_measureReadoutOverlay = nullptr; // Measure's live readout (mitcad#3551)
  QString m_loggedMeasurements = QStringLiteral("Annotations drawn: none");
  // Annotations (mitcad#702): what clicks on them do, and those
  // highlighted.
  AnnotationActions m_annotationActions;
  QStringList m_highlightedAnnotations;
  QString m_loggedAnnotationPlaces; // their labels' and lines' places as last logged
  QColor m_paper = QColor(0xd8, 0xdc, 0xe2); // the wireframe paper styles' faces
  bool m_gridShown = true;
  bool m_gridOnCurvedFace = false; // the sketch edited lies on a curved face: no grid drawn (mitcad#1853)
  double m_gridStep = 0.0; // mm; 0: follows the zoom
  QString m_gridUnit = QStringLiteral("mm"); // the design's length unit (mitcad#1210)
  occ::handle<LayoutGrid> m_grid;
  gp_Ax3 m_gridPlane;
  Graphic3d_ZLayerId m_gridLayer = Graphic3d_ZLayerId_UNKNOWN;
  int m_gridRebuilds = 0; // updateGrid's rebuilds so far (a 3D mouse motion's log counts them)
  // The hidden edges' dash period in model units (hiddenDashPeriodNow); 0
  // before the first.
  double m_hiddenDashPeriod = 0.0;
  // Preferences' Hidden edge style (mitcad#3313, setHiddenEdgeStyle).
  HiddenEdgeStyle m_hiddenEdgeStyle = HiddenEdgeStyle::NormalDashes;
  // Preferences' Body edge color and width (mitcad#3839, setBodyEdgeLook).
  BodyEdgeLook m_bodyEdgeLook;
  QString m_loggedBodyEdges; // logBodyEdges' last line
  // The sketch curves' dash period in model units (updateSketchDashes); 0
  // before the first (the lines solid until then).
  double m_sketchDashPeriod = 0.0;
  // The view's lines wider than a pixel are drawn as quads that reach half
  // their width beyond their ends (a core profile, OCCT patch 1840): the
  // sketch dashes are laid short by as much (setSketchDash).
  bool m_wideLineQuads = false;
  std::optional<CameraState> m_home;
  // The step of a camera change under way (runViewOperation), which a
  // failure names: set by fitCamera too, hence mutable.
  mutable const char* m_viewStep = nullptr;
  ViewCubeHomeButton* m_homeButton = nullptr;
  bool m_nativeControls = false;
  bool m_backgroundDark = false; // the view's background is dark
  QColor m_backgroundTop = QColor(237, 240, 245);
  QColor m_backgroundBottom = QColor(189, 196, 209);
  bool m_backgroundGradient = true;
  // The rendered view: the image, the pixels OCCT reads from it, and the
  // background texture that shows them.
  QImage m_renderedImage;
#ifdef __APPLE__
  std::shared_ptr<render::MacFrameLease> m_renderedSurface;
  std::shared_ptr<render::MacFrameDisplay> m_renderedSurfaceDisplay;
  QMetaObject::Connection m_renderedContextCleanup;
#endif
  occ::handle<Image_PixMap> m_renderedPixels;
  occ::handle<Graphic3d_Texture2D> m_renderedTexture;
  bool m_renderedMode = false;
  // The rendered image is out of a snapshot (takeOutRenderedImage).
  bool m_renderedTakenOut = false;
  // The camera and the window's size when the image was set.
  ViewPose m_renderedPose;
  // Navigation (isNavigating()): its state, its clock, and the timer that
  // ends a step's quiet time.
  ViewNavigation m_navigationState;
  QElapsedTimer m_navigationClock;
  QTimer* m_navigationTimer = nullptr;
  // What a navigation cost besides the view's frames, logged when it ends
  // (mitcad#768, "View navigation: ..."): the widgets over the view painted
  // again (each makes Qt compose the window's area under the view again at
  // that frame) and the Print Analysis overlays set.
  quint64 m_navigationFirstFrame = 0;
  int m_navigationRepaints = 0;
  QStringList m_navigationRepainted; // their object names
  int m_navigationPrintOverlays = 0;
  // Its frames' timing (mitcad#2967, view/NavigationTiming.hpp), logged
  // as "View navigation timing: ..." when it ends.
  NavigationTiming m_navigationTiming;
  // The frame rate in the view's corner (mitcad#7962): there while
  // Preferences › Diagnostics › Show frame rate is on, null otherwise.
  FrameRateLine* m_frameRateLine = nullptr;
  void showFrameRate(bool shown);
  // Lighter frames while the camera of a slow, large view moves (mitcad#7385,
  // view/MotionRelief.hpp).
  MotionRelief m_motionRelief;
  // The graphics card's time on a navigation's redraws (mitcad#8168), of the
  // context the view is attached to; and those it has ready, for the timing.
  FrameGpuTimer m_gpuTimer;
  void readGpuTimes();
  // At most the presented frame waits on the graphics card while that is the
  // slower one (mitcad#8159, view/FrameQueue.hpp): the fences (GLsync) of the
  // frame just drawn and of the one presented before it.
  FrameQueue m_frameQueue;
  void* m_drawnFence = nullptr;
  void* m_presentedFence = nullptr;
  quint64 m_framePresented = 0; // m_framesDrawn at the last presentation
  // The fence after a frame's commands, with Qt's context current.
  void fenceFrame();
  // Waits for the card where FrameQueue says so, so that the next frame takes
  // input no older than the one shown; the time that took (ms).
  double waitForCard();
  // The camera of the last frame of the whole scene.
  struct DrawnCamera {
    gp_XYZ eye;
    gp_XYZ center;
    gp_XYZ up;
    double scale = 0.0;
    double fieldOfView = 0.0;
    int projection = -1; // none drawn yet

    bool same(const DrawnCamera& other) const;
  };
  DrawnCamera m_drawnCamera;
  static DrawnCamera drawnCameraOf(const Graphic3d_Camera& camera);
  // The running frame, when it drew the whole scene, until Qt has presented
  // it (notePresented): what it drew and how long its redraw took.
  struct SceneFrame {
    bool whole = false;
    MotionLook look = MotionLook::Full;
    int bodies = 0;
    int bodyDraws = 0;
    double redrawMs = 0.0;
    double transferMs = 0.0; // read back from the view's own EGL context, into Qt's
  };
  SceneFrame m_sceneFrame;
  // When the last lighter frame was drawn (the view's frame clock, ns).
  qint64 m_lighterDrawnAt = -1;
  // Qt presented the last frame: its cost for the relief and the timing.
  void notePresented();
  // The whole scene asked for in full where the view shows a lighter frame
  // and the camera rests.
  void drawMotionInFull();
  // The drawings over the view it draws itself (addPaintLayer, mitcad#2296),
  // painted before each frame; gone when their owners went.
  std::vector<QPointer<ViewPaintLayer>> m_paintLayers;
  class RenderedImageQuad;
  occ::handle<RenderedImageQuad> m_renderedQuad;
  Graphic3d_ZLayerId m_renderedBodyLayer = Graphic3d_ZLayerId_UNKNOWN;
  Graphic3d_ZLayerId m_renderedImageLayer = Graphic3d_ZLayerId_UNKNOWN;
  QMargins m_overlayInsets;
  int m_messageRow = 0; // setMessageRow
  QMargins m_cubeInsets; // the cube's corner (setOverlayInsets, mitcad#2872)
  int m_badgeWidth = 0;
  std::vector<QRect> m_covered;
  QRect m_tabsRect; // setTabsRect
  std::vector<QRect> m_handleBoxes; // setHandleBoxes
  QPointer<const QObject> m_handleAreasOwner; // setHandleAreas
  std::vector<HandleArea> m_handleAreas;
  std::vector<QRect> m_topCards; // setTopCards
  int m_topCardsBottom = 0;
  std::vector<QRect> m_cardSlots; // setCardSlots (mitcad#5568)
  qreal m_cubeRatio = 1.0;       // the device pixel ratio applied to the cube
  // The selection look (Preferences › Display, mitcad#1803) and the device
  // pixel ratio its line widths are drawn at; as last logged.
  SelectionLook m_selectionLook;
  // The fully constrained curves' style (Preferences › Sketch, mitcad#3201)
  // and as last logged ("Sketch constrained curves:").
  ConstrainedCurveLook m_constrainedLook;
  QString m_loggedConstrainedCurves;
  // Plane color and Construction curve color (Preferences, mitcad#4680):
  // nothing for the default colours; the plane log line last written.
  std::optional<QColor> m_planeColor;
  std::optional<QColor> m_constructionColor;
  QString m_loggedPlaneColor;
  // The projected curves' line width (Preferences › Sketch, mitcad#4536),
  // as last logged ("Sketch projected curves:"), and the hover styles of
  // projected curves wider than the hover's lines, by the colour's RGB
  // value (projectedHoverStyle).
  ProjectedLineWidth m_projectedWidth = ProjectedLineWidth::Thin;
  QString m_loggedProjectedCurves;
  std::map<QRgb, occ::handle<Prs3d_Drawer>> m_projectedHovers;
  // The regions' fill (Preferences › Sketch › Profile fill, mitcad#4496)
  // and as last logged ("View profile fill:"); the hover of a region
  // outside setProfilesFirst, in the top layer as OCCT's own, its fill no
  // more opaque than the regions' (styleProfileHovers).
  ProfileFillLook m_profileFillLook;
  QString m_loggedProfileFill;
  occ::handle<Prs3d_Drawer> m_profileSightHover;
  qreal m_highlightRatio = 0.0;
  QString m_loggedSelectionLook;
  // The last edge or curve highlight drawn ("View highlight line:"), and as
  // last logged.
  QString m_drawnHighlightLine;
  QString m_loggedHighlightLine;
  // The last face or body highlight's fill and boundaries drawn ("View
  // highlight fill:", mitcad#4295), and as last logged.
  QString m_drawnHighlightFill;
  QString m_loggedHighlightFill;
  double m_cubeBaseSize = 0.0;   // the cube's size and font height at ratio 1
  double m_cubeBaseFont = 0.0;
  // The cube's corner at 100 % (widget pixels), its size in percent
  // (setCubeScale, mitcad#2071) and its measures as last logged.
  static constexpr int kCubeAreaBase = 190;
  static constexpr int kCubeOffsetBase = 100;
  int m_cubeScale = 100;
  int m_cubeLabelHeight = 100; // the face names' height in percent (mitcad#3131)
  CubeStyle m_cubeStyle = CubeStyle::Glass; // mitcad#4774
  bool m_cubeShown = true;                  // setCubeShown (mitcad#5428)
  bool m_cubeWanted = true;                 // setCubeShown's last, updateCubeShown (mitcad#7663)
  QString m_loggedCubeCorner;
  QString m_loggedCubeAxes; // logCubeAxes (mitcad#5669)
  CubeProjection m_cubeProjection = CubeProjection::FollowView; // mitcad#774
  // Anaglyph 3D (mitcad#1449): on or off, the projection to go back to when
  // it ends, and its stereo depth and convergence (relative, as OCCT's).
  bool m_anaglyph = false;
  bool m_monoPerspective = false;
  bool m_inPanes = false; // setInPanes (mitcad#7663)
  double m_stereoDepth = 0.05;
  double m_stereoConvergence = 1.0;
  // The fields of view of the focal lengths (mitcad#1717), degrees: the
  // perspective camera's (OCCT's default until the settings set it) and
  // Anaglyph 3D's (50 mm). The focal lengths as set, for the log.
  double m_perspectiveFieldOfView = 45.0;
  double m_anaglyphFieldOfView = 26.99147;
  double m_focalLength = 0.0;
  double m_anaglyphFocalLength = 0.0;
  // The camera's projection as the view keeps it: a stereo one with
  // Anaglyph 3D's depth and convergence while it is on, otherwise a
  // stereo one goes back to m_monoPerspective's (a camera saved before
  // Anaglyph 3D was switched); and the field of view in force
  // (mitcad#1717), with the height at the target kept.
  void keepProjection(Graphic3d_Camera& camera) const;
  // Perspective with Orthographic Faces (mitcad#2473): on or off.
  bool m_orthographicFaces = false;
  bool m_editingSketch2d = false;
  // The projection the mode gives a mono camera with its height preserved.
  // A 2D sketch edit stays orthographic. Elsewhere a 3D mouse motion that
  // turns the view (mitcad#4106) and live MCP's camera stream use
  // perspective. True when the projection changed.
  bool followFaces(Graphic3d_Camera& camera) const;
  // Apply the rule before a frame, including to the ends of an animation.
  // Outside a 2D sketch, a turn away from a face starts in perspective.
  void followFacesInView();
  // An animation of the view ended where it was going (its cameras keep
  // the projection and field of view it started with).
  void endViewAnimation();
  // The field of view and projection of the camera's last logged line
  // "Camera field of view …" (mitcad#1717); empty for an orthographic one.
  QString m_loggedLens;
  // "stereo", "perspective" or "orthographic": the camera's projection, as
  // the log names it.
  QString projectionName() const;
  // up, down, left, right, cw, ccw
  std::vector<std::pair<QString, QToolButton*>> m_cubeArrows;
  bool m_cubeFaceOn = false; // the view looks straight at a face
  std::vector<CubeArrow> m_shownCubeArrows; // publishCubeArrows
  QTimer* m_restTimer = nullptr;
  QString m_loggedCamera;
  QString m_restedView; // the eye and scale when the camera last rested
  double m_loggedGridStep = -1.0;
  QString m_restingCamera; // the camera when the rest timer started
  quint64 m_cameraChanges = 0; // cameraChanges()
  // What the mouse was last over, for hovered(); its object may have left the
  // view since the last frame (mitcad#7824).
  HeldOwner m_hoveredOwner;
  // Where the mouse was last on it, for hoverMoved(), and whether it moved
  // over the view since the last frame.
  std::optional<std::array<double, 3>> m_hoveredPoint;
  bool m_hoverMoved = false;
  // A hover pick was held back during the navigation (hoverHeldBack).
  bool m_hoverHeldBack = false;
  // The hover's colour, and the rest of the hovered tangent chain
  // (setHoverChain, mitcad#290).
  QColor m_hoverColor = viewColor(ColorRole::Hover, false);
  // The hover's colour as last logged ("View hover color:", mitcad#3270).
  QString m_loggedHoverColor;
  occ::handle<AIS_Shape> m_hoverChain;
  // The item it goes on from (its body, mitcad#7106).
  SelectionItem m_hoverChainItem;
  // setInputHoverColor (mitcad#3180): whether the hover's colour is a
  // command input's, the hover styles of the colours put in its place over
  // objects it is not readable on (by their RGB value), and the last
  // "Command hover" line logged.
  bool m_inputHover = false;
  std::map<QRgb, occ::handle<Prs3d_Drawer>> m_readableHovers;
  QString m_loggedCommandHover;
  // setPlanePickCue (mitcad#3231): on, the mark drawn of the hovered plane
  // and the plane it marks, and the log line last written.
  bool m_planePickCue = false;
  occ::handle<AIS_Shape> m_planeHoverCue;
  occ::handle<AIS_Shape> m_planeHoverSource;
  QString m_loggedPlaneHoverCue;
  // setOriginPlanesOver (mitcad#4299): on; the origin planes a click picks
  // among the datums (made by setDatums), the layer they are drawn in over
  // the bodies while it is on, and their hover's style there.
  bool m_originPlanesOver = false;
  std::vector<occ::handle<AIS_Shape>> m_originPlanes;
  Graphic3d_ZLayerId m_originPlaneLayer = Graphic3d_ZLayerId_UNKNOWN;
  occ::handle<Prs3d_Drawer> m_originPlaneHover;
  QString m_loggedOriginPlanesOver = QStringLiteral("off");
  // Logs the planes drawn over the bodies when that changed.
  void logOriginPlanesOver();
  // Whether the owner is one of m_originPlanes while they are drawn over
  // the bodies.
  bool isOriginPlaneOver(const occ::handle<SelectMgr_EntityOwner>& owner) const;
  // An origin plane in the layer over the bodies with its hover there, or
  // back in the default layer with the hover it had (setOriginPlanesOver).
  void placeOriginPlane(const occ::handle<AIS_Shape>& plane);
  // setBrowserHover (mitcad#1022): what the row stands for, the shadows
  // drawn of the bodies' presentations (in sight and through the others),
  // and what they were made from (each presentation with its placement),
  // to make them again when a body was drawn anew or moved.
  struct BrowserHover {
    bool shown = false;
    std::string body;
    std::string occurrence;
    std::set<std::string> occurrences; // several, in place of `occurrence`
  };
  BrowserHover m_browserHover;
  std::vector<occ::handle<Graphic3d_Structure>> m_browserHoverShadows;
  std::vector<std::pair<const void*, const void*>> m_browserHoverSources;
  Graphic3d_ZLayerId m_browserHoverLayer = Graphic3d_ZLayerId_UNKNOWN;
  DatumDisplay m_browserDatumHover;
  occ::handle<Graphic3d_Structure> m_browserDatumStructure;
  void drawBrowserDatumHover();
  // The presentations setBrowserHover shows now, with their sources, and
  // how many bodies they are of (`bodies`: a body's faces and its edges
  // drawn apart are one).
  std::vector<occ::handle<Graphic3d_Structure>> browserHoverPresentations(
      std::vector<std::pair<const void*, const void*>>& sources, int* bodies = nullptr) const;
  // The shadows made again from them; how many bodies they show.
  int drawBrowserHover();
  // After a scene change: drawn again when a body shown changed.
  void refreshBrowserHover();
  // Shaded with Hidden Edges on Hover (mitcad#5160, its look mitcad#5425):
  // the body under the pointer in the view, while no Browser row is
  // hovered, in its own colour: its presentation as drawn, a faint veil of
  // it in its own colour through everything (a shadow in the hidden-edge
  // layer, under the immediate layers), and its edges (the style's faces
  // draw none) twice: all of them in HoverHiddenEdge, against no depth and
  // leaving none (m_hoverRevealHidden in m_hoverRevealHiddenLayer), then
  // those in sight in the Body edge color and width against the scene's
  // depth (m_hoverRevealSightLayer), which cover the first where nothing
  // hides them. Never meshed, no hidden lines computed, never picked. Its
  // edges' two objects are kept for the body last shown and its shape
  // (m_hoverRevealSource), so that pointing at it again computes nothing.
  BrowserHover m_hoverReveal;
  // The component Alt+Shift would take (mitcad#8142): the other bodies of the
  // occurrence under the pointer, drawn as a hovered Browser row's; body and
  // occurrence name the one under the pointer, which the view's own hover
  // draws. Followed with every frame and when the pointer leaves, as the
  // revealed body; logged "View component hover: O1/O2, 1 other body" / "none".
  BrowserHover m_wholeHover;
  void updateWholeHover();
  occ::handle<AIS_Shape> m_hoverRevealHidden; // HiddenEdgeLines, solid
  occ::handle<AIS_Shape> m_hoverRevealEdges;  // in sight
  TopoDS_Shape m_hoverRevealSource;
  QString m_hoverRevealLook; // the colour in sight and the width, set on the lines
  // The veil drawn now (none: no reveal).
  std::vector<occ::handle<Graphic3d_Structure>> m_hoverRevealShadows;
  // The look last logged ("View hover reveal look: …").
  QString m_loggedHoverRevealLook;
  Graphic3d_ZLayerId m_hoverRevealHiddenLayer = Graphic3d_ZLayerId_UNKNOWN;
  Graphic3d_ZLayerId m_hoverRevealSightLayer = Graphic3d_ZLayerId_UNKNOWN;
  // The pointer left the view (a Leave) and has not moved in it since: no
  // body revealed.
  bool m_pointerOutside = false;
  // The hover's whole body shown now, or none: in that style, outside a
  // sketch's edit and the rendered view, not during a navigation
  // (hoverHeldBack), not with the pointer out of the view (to a Browser
  // row: it shows again when the pointer moves onto the body in the view);
  // a Browser row's hover drawn meanwhile wins. Logged when it changes
  // ("View hover reveal: <body> shown", "View hover reveal: hidden").
  // Called with every frame, when the pointer leaves the view and when the
  // style, a sketch's edit or the rendered view changes.
  void updateHoverReveal();
  // The revealed body as logged: its uid, " in <occurrence>" when placed
  // by one.
  QString hoverRevealName() const;
  // The hover target drawBrowserHover draws: the Browser row's, else the
  // view's revealed body, else none.
  const BrowserHover* drawnHover() const;
  // The revealed body (its presentations as browserHoverPresentations
  // found them): its veil and its edges in sight and behind its faces, or
  // none (entry null).
  void drawHoverReveal(const BodyEntry* entry, const std::vector<occ::handle<Graphic3d_Structure>>& presentations);
  // The image references drawn, one object for a layer's, and their
  // textures, by digest and opacity (setImageReferences, mitcad#782).
  std::vector<occ::handle<AIS_InteractiveObject>> m_imageReferences;
  struct ImageTexture {
    occ::handle<Graphic3d_Texture2D> texture;
    bool opaque = false; // no pixel see-through, the opacity counted in
  };
  QHash<QString, ImageTexture> m_imageTextures;
  QString m_loggedImageReferences = QStringLiteral("Image references drawn: none");
  bool m_loggedImageLayer = false;
  // The point clouds drawn (setPointClouds, mitcad#2240).
  std::vector<occ::handle<AIS_InteractiveObject>> m_pointClouds;
  QString m_loggedPointClouds = QStringLiteral("Point clouds drawn: none");
  // A UI test's marker size for every cloud, 0 for none (setTestPointSize).
  double m_testPointSize = 0.0;
  // The decals drawn, their textures by digest and opacity, and their
  // pictures by digest (setDecals, mitcad#2244).
  std::vector<occ::handle<AIS_InteractiveObject>> m_decalObjects;
  QHash<QString, occ::handle<Graphic3d_Texture2D>> m_decalTextures;
  std::vector<DecalShown> m_drawnDecals;
  QHash<QString, QImage> m_drawnDecalImages;
  QString m_loggedDecals = QStringLiteral("Decals drawn: none");
  // A 3D mouse's motion (setSpaceMouseRates, mitcad#951): its rates, the
  // clock between its frames and their pacing (mitcad#1023), the orbit's
  // centre taken as it began, and what it did so far (logged when it ends).
  void stepSpaceMouse();
  void endSpaceMouse();
  // Live MCP's camera stream (moveCameraMotion, mitcad#3224,
  // view/CameraMotionView.cpp): the poses waiting for a frame, the
  // connection that runs it and the frames drawn meanwhile; stepCameraMotion
  // applies the frame's pose, applyMotionPose places a pose at once.
  struct CameraMotion {
    LatestPose<CameraState> poses;
    QString connection;
    bool active = false;
    quint64 frames = 0;
  };
  void stepCameraMotion();
  void applyMotionPose(const CameraState& pose);
  CameraMotionCounts cameraMotionCounts(quint64 pose) const;
  CameraMotion m_cameraMotion;
  // What moved the camera (noteCameraCause): noted for the next frame, and
  // as the last frame that moved it showed.
  std::optional<CameraCause> m_cameraCauseNoted;
  QString m_cameraCauseNotedConnection;
  CameraCause m_cameraCauseShown = CameraCause::Command;
  QString m_cameraCauseShownConnection;
  // A stream of poses began or ended: the next drawn frame emits
  // cameraChanged even when the camera kept still.
  bool m_cameraStatePending = false;
  SpaceMouseRates m_spaceMouse;
  QElapsedTimer m_spaceMouseClock;
  SpaceMouseFramePacer m_spaceMousePacer;
  SpaceMouseTiming m_spaceMouseTiming; // its frames, as logged
  int m_spaceMouseGridRebuilds = 0; // m_gridRebuilds as its previous frame began
  std::optional<gp_Pnt> m_spaceMousePivot;
  // Orbit center Selection (mitcad#4007): its hook, whether this motion
  // asked it already, and the last turn's centre (UI tests).
  std::function<std::optional<SpaceMouseSelectionCenter>()> m_spaceMouseSelectionCenter;
  bool m_spaceMouseSelectionAsked = false;
  std::optional<gp_Pnt> m_lastSpaceMousePivot;
  void takeSpaceMouseSelectionPivot();
  double m_spaceMouseTurned = 0.0; // degrees
  double m_spaceMousePanned = 0.0; // view heights
  double m_spaceMouseStartScale = 0.0; // the camera's scale as it began (the zoom logged)
  // The motion has turned the camera (spaceMouseMotionTurns, mitcad#4106):
  // Perspective with Orthographic Faces is perspective until it rests.
  bool m_spaceMouseTurnsView = false;
  // Applies spaceMouseMotionTurns to the view's camera before and after a
  // step (`turning`: the step's rates turn it).
  void followSpaceMouseTurn(Graphic3d_Camera& camera, bool turning);
  std::optional<QString> m_spaceMouseConnection; // ui_navigate's connection (mitcad#3226)
  // The wheel ignored during a 3D mouse motion and shortly after it
  // (mitcad#1981: the driver's emulated wheel input zoomed against it),
  // and the keys that arrive then logged; spaceMouseNow() is its clock.
  SpaceMouseWheelGuard m_spaceMouseWheel;
  QElapsedTimer m_spaceMouseWheelClock;
  std::int64_t spaceMouseNow();
  // View › Turntable's turn (startTurntable, mitcad#3249): its axis, the
  // camera it began at and the one its last step set (a camera moved by
  // anything else stops it), its clock and the angle turned in all.
  // stepTurntable moves the camera at each frame.
  struct LiveTurntableState {
    gp_Ax1 axis;
    occ::handle<Graphic3d_Camera> start;
    occ::handle<Graphic3d_Camera> last;
    QElapsedTimer clock;
    double time = -1.0; // the clock's seconds at the last step (-1: none yet)
    double angle = 0.0; // degrees
    int turns = 0;      // the full turns logged
    double speed = 0.0; // degrees a second, as last logged
    bool posed = false; // a playback posed the bodies while it turned (logged once)
  };
  void stepTurntable();
  std::optional<LiveTurntableState> m_turntable;
  // Export Turntable's Preview (mitcad#5433): the camera it set last (null
  // while none plays).
  occ::handle<Graphic3d_Camera> m_turntablePreviewLast;
  // PlaybackPoses alive (mitcad#3568).
  int m_playbackPoses = 0;
  // The Center of Mass marker (setCenterOfMass, mitcad#1094): the point
  // drawn and its tooltip, the marker, and the image's tone and ratio.
  void paintCenterOfMass();
  bool centerOfMassToolTip(const QPoint& at, const QPoint& global);
  std::optional<gp_Pnt> m_centerOfMassAt;
  QString m_centerOfMassTip;
  occ::handle<AIS_Shape> m_centerOfMass;
  bool m_centerOfMassFollowsTone = false;
  QString m_loggedCenterOfMass = QStringLiteral("Center of Mass drawn: none");
  // The orbit's center (setOrbitCenter, mitcad#1791,
  // view/OrbitCenterView.cpp). orbitPivot: what an orbit or a turn turns
  // about, `cursor` (device pixels) where it starts when it has one: the
  // fixed center, else with Orbit center Cursor the model point under the
  // cursor, else the middle of what is shown. modelPointAt: the nearest
  // model point under a pixel (nothing that keeps its place on the screen,
  // such as the cube); pickedModelPoint the same from the last pick.
  gp_Pnt orbitPivot(const std::optional<NCollection_Vec2<int>>& cursor);
  std::optional<gp_Pnt> modelPointAt(const NCollection_Vec2<int>& pixel);
  std::optional<gp_Pnt> pickedModelPoint() const;
  // The marker: at the fixed center while it is set, else at a Cursor
  // orbit's point until the navigation ends.
  void showOrbitMarker(const std::optional<gp_Pnt>& at);
  std::optional<gp_Pnt> m_orbitCenter;
  std::optional<gp_Pnt> m_lastOrbitPivot;
  occ::handle<AIS_Shape> m_orbitMarker;
  std::optional<gp_Pnt> m_orbitMarkerAt;
  // The model point under the right click that asked for the context menu,
  // and where (global).
  std::optional<gp_Pnt> m_contextPoint;
  QPoint m_contextPointGlobal;
  Qt::KeyboardModifiers m_contextMenuKeys = Qt::NoModifier;
  // The pick list (setPickListNames, mitcad#1703, view/PickListView.cpp):
  // a left press arms it, the timer opens it unless the press moved, went
  // up or was cancelled first; while it is open after a press, that
  // press's moves and release are the list's (no orbit, window or click).
  struct PickListEntry {
    SelectionItem item;
    HeldOwner owner;
    double depth = 0.0;
    // The point a click on it takes, while setPointPickCue is on
    // (pointPickAt, mitcad#3544).
    std::optional<gp_Pnt> point;
  };
  std::vector<PickListEntry> pickListAt(const QPointF& position);
  void armPickList(Qt::MouseButton button, Qt::MouseButtons buttons);
  void disarmPickList();
  void openPickList();
  void closePickList(const QString& why);
  void hoverPickListRow(int row);
  // The hover's look drawn through the bodies (mitcad#4237): a copy of the
  // highlight style in the Browser hover's layer, without a depth test.
  occ::handle<Prs3d_Drawer> hoverThroughStyle(const occ::handle<Prs3d_Drawer>& style) const;
  void choosePickListRow(int row, Qt::KeyboardModifiers modifiers);
  QString pickListWords(const SelectionItem& item) const;
  std::function<QString(const SelectionItem&)> m_pickListNames;
  std::optional<PickListThings> m_pickListThings; // mitcad#7845
  QTimer* m_pickListTimer = nullptr;
  PickList* m_pickList = nullptr;
  std::vector<PickListEntry> m_pickListEntries;
  // The owner of the row under the pointer, drawn as the view's hover.
  HeldOwner m_pickListHovered;
  QPointF m_pickListPosition;
  bool m_pickListArmed = false;
  bool m_pickListHeld = false;
  // setPointPickCue (mitcad#3544): the input whose picks are marked (empty:
  // none), the layer that draws the mark, where it is (the design's
  // coordinates as drawn) and the line last logged of it; the close-up
  // beside the pick list and the row it marks as last logged.
  QString m_pointPickInput;
  bool m_pointPickFaces = true; // a flat face's middle is such a point
  ViewPaintLayer* m_pointCueLayer = nullptr;
  std::optional<gp_Pnt> m_pointCueAt;
  QString m_loggedPointCue;
  PickCloseUp* m_pickCloseUp = nullptr;
  int m_loggedCloseUpRow = -1;
  // When the view last logged that the wheel reached it (wheelEvent,
  // mitcad#2414: UI tests tell the wheel the Browser's rows take from the
  // view's), at most twice a second.
  QElapsedTimer m_wheelLogClock;
  // Smooth wheel zoom (mitcad#3367, view/WheelZoomGlide.hpp): a detented
  // wheel's steps glide over the next frames (glideWheelZoom), each frame
  // taking its share by the time since the last one (stepWheelGlide, from
  // paintGL), about where the cursor was at the last step (device pixels;
  // none without Zoom about the cursor). The camera as the glide's last
  // frame left it: a camera that moved otherwise since (a fit, a view turn,
  // a camera glide, the 3D mouse) drops the rest; a fit still pending when a
  // step comes is made before it (mitcad#3926). With Smooth view
  // transitions off or the system's reduced motion on, the wheel zooms at
  // once (smoothWheelZoom); the reduced-motion setting is read again at
  // the first wheel step after the window is activated (m_reducedMotion:
  // not yet read), never during the activation itself.
  void glideWheelZoom(double steps, const std::optional<NCollection_Vec2<int>>& at);
  void stepWheelGlide();
  void finishWheelGlide();
  void zoomWheelGlide(double steps);
  void endWheelGlide(const QString& how);
  bool wheelGlideCameraMoved() const;
  bool smoothWheelZoom();
  WheelZoomGlide m_wheelGlide;
  QElapsedTimer m_wheelGlideClock;
  std::optional<NCollection_Vec2<int>> m_wheelGlideAt;
  occ::handle<Graphic3d_Camera> m_wheelGlideCamera;
  // The glide's wheel steps, its frames and the logarithm of the zoom it
  // has handed out, logged as it ends ("View wheel zoom glided: …").
  int m_wheelGlideSteps = 0;
  int m_wheelGlideFrames = 0;
  double m_wheelGlideLog = 0.0;
  // The time each frame of the glide counts (ms) in place of the clock's,
  // for UI tests (MITCAD_TEST_WHEEL_GLIDE_FRAME_MS, mitcad#3487): a glide
  // then takes the same frames however slowly a busy machine draws them;
  // 0 or less: the clock's time.
  double m_wheelGlideTestFrameMs = 0.0;
  std::optional<bool> m_reducedMotion;
  // Pointer moves to the frame that shows them (MITCAD_LOG_TIMING,
  // mitcad#2997): the first move over the view that no frame drew yet and
  // the moves since (seen before any handler of them), then, for the frame
  // that drew them, the time from that move until the frame began, until
  // Qt presented it (frameSwapped: "Timing pointer to frame").
  struct PointerTiming {
    QElapsedTimer moved;
    int moves = 0;
    QElapsedTimer drawnSince;
    double drawnAfterMs = 0.0;
    int drawnMoves = 0;
  };
  PointerTiming m_pointerTiming;
  // The last frame's drawing (paintGL), from its start and its end in
  // nanoseconds of the view's frame clock (OcctViewer.cpp), for the frame
  // swap's line (MITCAD_LOG_TIMING, mitcad#5649):
  // how much of the time between two presented frames was spent before
  // the frame was drawn (the window's thread at other work, or waiting for
  // the model), drawing it, and after it until Qt presented it.
  struct FrameDrawing {
    qint64 began = -1;
    qint64 ended = -1;
  };
  FrameDrawing m_frameDrawing;
  // The running frame's redraw (handleViewRedraw) on the same clock
  // (mitcad#5714): what comes before it in the frame's events is the
  // picking under the pointer and the camera's moves. -1: not drawn.
  FrameDrawing m_frameRedraw;
  // What this thread did in that redraw, for the frame's line (mitcad#6489):
  // the rest of it the thread was blocked, as by a software renderer.
  QString m_frameRedrawThread;
  // Whether it drew the whole scene or only the immediate layers over the
  // scene kept (mitcad#6488).
  bool m_frameWhole = false;

  // The orientation cube's place and its move (mitcad#3347,
  // OcctViewerCubePlace.cpp; view/CubePlace.hpp).
  // The default place's square: the upper right corner less the cube
  // insets (setOverlayInsets), as the layouts place it.
  QRect defaultCubeSquare() const;
  // The saved place resolved against cubeRoom(), the cards and the badge
  // (the default place's square at the default place).
  CubePlacement resolvedCubePlacement() const;
  // The square shown now: the dragged one during a move, else the resolved
  // place's.
  QRect cubeSquare() const;
  // The cube's middle in the square (cubeOffset from its upper right
  // corner), widget pixels.
  QPoint cubeMiddle() const;
  // The anchor OCCT keeps the cube at during a live resize: the place's, or
  // during a move the corner nearest the square.
  CubeAnchor cubePersistenceAnchor() const;
  // The handle, the snap lines and the application's events they need;
  // made once by the constructor.
  void setupCubeMove();
  // The square moved for another reason than a resize, the insets or the
  // size (a new place, the room, the badge, a drag): the cube, its buttons
  // and the overlays that keep clear of it follow.
  void cubeCornerMoved();
  // The handle at the square's lower right, shown while the pointer is
  // over the square, during a move or with focus; logs the place.
  void placeCubeHandle();
  void logCubePlace();
  // The application's events while the corner may move (eventFilter):
  // Space over the corner, a press on the handle or with Space held, the
  // drag, its release and Escape; Tab from the Home button to the handle,
  // the handle's focus and its keys (mitcad#3453). True: the event is the
  // move's.
  bool cubeMoveEvent(QObject* watched, QEvent* event);
  void setCubeHover(bool over);
  void beginCubeMove(const QPoint& at, bool handle);
  void dragCubeTo(const QPoint& at);
  void endCubeMove(bool cancel);
  void resetCubePlace();
  // An arrow key on the focused handle (mitcad#3453): the corner one step
  // of the snap distance that way, kept in the free area, saved as a drop.
  void stepCubePlace(const QPoint& step);
  // The open hand while Space is held over the corner, the closed one
  // during a move (an override cursor of the application's).
  void updateCubeMoveCursor();
  CubePlace m_cubePlace;
  QRect m_cubeRoom; // setCubeRoom; null: the whole view
  std::vector<CubeCard> m_cubeCards;
  QRect m_badgeArea;
  CubePlacement m_cubePlacement; // as last placed (placeCubeHandle)
  QString m_loggedCubePlace;
  QString m_loggedCubeHandle; // "Orientation cube handle at x,y" or "… hidden"
  struct CubeMove {
    QPoint pressAt; // widget pixels
    QPoint grab;    // the pointer's offset from the square's upper left
    QRect from;     // the square at the press
    QRect square;   // where it is now, snapped
    Qt::Edges edges;
    bool moved = false; // further than a click
    bool handle = false;
  };
  std::optional<CubeMove> m_cubeMove;
  bool m_cubeHover = false; // the pointer over the corner's square
  bool m_spaceHeld = false; // Space held over the corner, taken by the view
  int m_cubeCursor = -1;    // the override cursor's shape set (-1: none)
  ViewCubeHomeButton* m_cubeHandle = nullptr;
  QWidget* m_cubeSnapLines = nullptr;

  // The orientation cube's Pan and Zoom controls (mitcad#3794, GitHub
  // mitcad/Mitcad#1307; OcctViewerCubeNavigate.cpp): two glass capsules in
  // the corner's square, below the left arrow, that pan or zoom the view
  // while dragged with the left button, whatever the mouse mapping, by its
  // pan and zoom speeds. Made once by the constructor.
  void setupCubeNavigate();
  // Their size and icons' size at the cube's size (sizeCubeButtons).
  void sizeCubeNavigate();
  // Their place in the square (placeCubeArrows), logged as
  // "Orientation cube navigation controls <size> %: pan ... zoom ...".
  void placeCubeNavigate();
  // A press, move or release that a control took (`global`: screen
  // pixels; `buttons`: the buttons held after it).
  void cubeNavigatePress(NavigationAction action, const QPointF& global);
  void cubeNavigateMove(const QPointF& global, Qt::MouseButtons buttons);
  void cubeNavigateRelease(const QPointF& global, Qt::MouseButtons buttons);
  // The drag's end: the synthetic button up, the navigation ended; logs
  // whether it moved the view. `cancel`: cut off (cancelPointerInteraction).
  void endCubeNavigate(bool cancel);
  // Whether `widget` is one of the two controls.
  bool isCubeNavigateControl(const QObject* widget) const;
  // OcctViewer.cpp: the synthetic left button of the drag down or up, and
  // its moves, with the keys of the action's own (as the pointer move
  // gesture's, kMovePan and kMoveZoom); `device`: device pixels.
  void cubeNavigateButton(NavigationAction action, const QPointF& device, bool down);
  bool cubeNavigateStep(NavigationAction action, const QPointF& device);
  struct CubeNavigate {
    NavigationAction action = NavigationAction::None;
    QPointF pressAt;     // screen pixels
    QPointF start;       // the synthetic pointer's start: the free area's middle, device pixels
    QPointF point;       // where it is now, device pixels
    bool moved = false;  // further than a click
    CameraState camera;  // at the press
  };
  std::optional<CubeNavigate> m_cubeNavigate;
  // A drag that ended, until the camera rests after it (its log line).
  std::optional<CubeNavigate> m_cubeNavigateEnded;
  ViewCubeHomeButton* m_cubePan = nullptr;
  ViewCubeHomeButton* m_cubeZoom = nullptr;
  QString m_loggedCubeNavigate;
  // The selection's face fills (mitcad#5809): the layer they are blended in
  // with the bodies' frame, last of the layers that are not immediate, and
  // how many fills and a selected body's face shadows the last highlights
  // drew there, as last logged ("View selection fills with the bodies").
  Graphic3d_ZLayerId m_selectionFillLayer = Graphic3d_ZLayerId_UNKNOWN;
  int m_selectionFills = 0;
  int m_selectionFillShadows = 0;
  QString m_loggedSelectionFills;
  // A test flight's or a flight mode's picture (mitcad#6077,
  // view/FlightView.cpp).
  bool flightKeyEvent(QEvent* event);
  // Another picture of a body, mirrored; its objects are null while the body
  // is not in the view.
  struct MirroredBody {
    std::string uid;
    std::string occurrence;
    occ::handle<AIS_Shape> source; // the body's own object it was made from
    TopLoc_Location placement;
    std::array<occ::handle<AIS_Shape>, 3> objects; // the body, its hidden and its visible edges
  };
  // Makes the images whose bodies came or changed, and takes away those
  // whose bodies went.
  void showMirroredBodies();
  void clearMirroredBody(MirroredBody& image);
  struct FlightPicture {
    bool on = false;
    bool flown = false;
    bool shown = false; // a picture was drawn
    bool cube = true;   // what the view had before
    CameraProjection projection = CameraProjection::Orthographic;
    double cell = 1.0; // the smallest grid's, m
    occ::handle<Graphic3d_Camera> start;
    simulate::GroundPlace ground;  // of the last picture
    simulate::GroundPlace rest;    // of the steady flight
    simulate::FlightCamera camera; // the user's, in the ground's axes
    std::vector<occ::handle<AIS_InteractiveObject>> objects;
    gp_Trsf mirror;
    std::vector<MirroredBody> mirrored;
    int loggedImages = 0;
  };
  FlightPicture m_flight;
  // The looks a first selection draws, drawn once early (mitcad#5714): a
  // look drawn for the first time makes its shader program in that frame
  // (0.13 s with a software renderer), and a feature selected from the
  // timeline drew its hidden faces' dashed lines as the first dashed lines
  // of the session, on the path of a double-click that edits it. After the
  // view's first frame, a dashed segment far below a pixel, styled as those
  // lines, is drawn for one frame and taken away.
  // With it the two looks a dense sketch's edit drew first (mitcad#6489): a
  // whole sketch's highlight's points, outside the view, and a picture over
  // the view (sketch mode's overlay), of clear pixels.
  void warmLooks();
  void takeLookWarmerAway();
  occ::handle<AIS_Shape> m_lookWarmer;
  std::vector<occ::handle<AIS_InteractiveObject>> m_moreLookWarmers;
  bool m_looksWarmed = false;

public:
  // A sheet part at a stage of its folding (mitcad#6759,
  // view/SheetStageOverlay.cpp): its triangles and edges at each place, in
  // place of the body, which the caller leaves out of setBodies; never
  // picked. The same mesh with other points moves it. None, an empty mesh
  // or no place clears it. Logs "Sheet stage: …" when it changes.
  void setSheetStage(const std::shared_ptr<const sheet::StageMesh>& mesh, const std::vector<SheetStagePlace>& places);

private:
  std::vector<occ::handle<AIS_InteractiveObject>> m_sheetStages;
  std::vector<SheetStagePlace> m_sheetStagePlaces;
  bool m_sheetStageDark = false;
  QString m_loggedSheetStage = QStringLiteral("Sheet stage: none");
};

} // namespace mitcad
