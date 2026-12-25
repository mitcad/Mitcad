// SPDX-License-Identifier: MIT
#ifdef _WIN32
// Before any OCCT header: Standard_Macro.hxx defines NOGDI and NOUSER, which
// would hide wglGetCurrentDC() and WindowFromDC().
#include <windows.h>
#endif
// OCCT's OpenGL headers before Qt's: on macOS Qt's qopengl.h brings in
// <OpenGL/gl3.h>, whose function pointer types clash with OCCT's glext.h
// unless OCCT's come first (as in OCCT's own Qt samples).
#include <OSD_Parallel.hxx>
#include <OpenGl_ArbFBO.hxx>
#include <OpenGl_Context.hxx>
#include <OpenGl_FrameBuffer.hxx>
#include <OpenGl_GlCore32.hxx>
#include <OpenGl_GraphicDriver.hxx>
#include <OpenGl_GlCore11.hxx>
#include <OpenGl_Group.hxx>
#include <OpenGl_ShaderManager.hxx>
#include <OpenGl_ShaderProgram.hxx>
#include <OpenGl_Workspace.hxx>
#include <OpenGl_View.hxx>
#include <OpenGl_Window.hxx>

#include "OcctViewer.hpp"

#include "PickContext.hpp"
#include "framework/ChromeStyle.hpp"
#include "framework/Icons.hpp"
#include "framework/BusyTurns.hpp"
#include "framework/Cursors.hpp"
#include "framework/GlassCard.hpp"
#include "framework/HangWatchdog.hpp"
#include "framework/MenuBarReveal.hpp"
#include "framework/PreviewHold.hpp"
#include "framework/Theme.hpp"
#include "platform/MacChrome.hpp"
#include "platform/PrecisionTouchpad.hpp"
#include "platform/PresentDiagnostics.hpp"
#include "framework/Diagnostics.hpp"
#include "framework/DisplayPlatform.hpp"
#include "framework/OpeningEdges.hpp"
#include "framework/PaneMotion.hpp"
#include "framework/PickSearchNotes.hpp"
#include "framework/TestSync.hpp"
#include "framework/ViewGhosts.hpp"
#include "mitcad/geometry/datum.hpp"
#include "mitcad/geometry/import.hpp"
#include "view/CameraHeight.hpp"
#include "view/CameraTurn.hpp"
#include "view/OrbitTurn.hpp"
#include "view/MouseGestureGuide.hpp"
#include "view/DefaultView.hpp"
#include "view/FaceProjection.hpp"
#include "view/BodyStencil.hpp"
#include "view/StereoProjection.hpp"
#include "view/AnchoredDashes.hpp"
#include "view/HiddenEdgeLines.hpp"
#include "view/HiddenEdgeStylePreference.hpp"
#include "view/HighlightSlice.hpp"
#include "view/InstancedCopies.hpp"
#include "view/SketchDashLines.hpp"
#include "view/PickFacing.hpp"
#include "view/PickGrid.hpp"
#include "view/PickSpread.hpp"
#include "view/SectionHatch.hpp"
#include "view/ViewCube.hpp"
#include "view/ViewCubeLabel.hpp"
#include "view/ViewEdges.hpp"
#include "view/MeshShading.hpp"
#include "view/ViewTessellation.hpp"
#include "mitcad/io/apex_mesh.hpp"
#include "view/TexturedBody.hpp"
#include "view/ViewPaintLayer.hpp"
#include "view/ViewViewport.hpp"
#include "view/WindowBoxLook.hpp"
#include "view/ViewportSamples.hpp"
#include "view/MeasurementWire.hpp"
#include "view/OrbitRoll.hpp"
#include "view/ViewGlState.hpp"
#include "sketch/PointMarkers.hpp"
#include "sketch/SketchPreferences.hpp" // Pause alignment hints with (mitcad#4771)
#ifdef __APPLE__
#include "render/MacFrameDisplay.hpp"
#endif

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <cstdlib>
#include <cstdint>
#include <cstring>
#include <exception>
#include <initializer_list>
#include <iterator>
#include <limits>
#include <map>
#include <optional>
#include <tuple>
#include <typeinfo>
#include <unordered_map>
#include <unordered_set>
#include <utility>

#include <QApplication>
#include <QCoreApplication>
#include <QCursor>
#include <QEvent>
#include <QGuiApplication>
#include <QHelpEvent>
#include <QKeyEvent>
#include <QKeySequence>
#include <QMouseEvent>
#include <QNativeGestureEvent>
#include <QOpenGLContext>
#include <QOpenGLExtraFunctions>
#include <QOpenGLFunctions>
#include <QPainter>
#include <QElapsedTimer>
#include <QPointer>
#include <QPointingDevice>
#include <QRegularExpression>
#include <QScopeGuard>
#include <QScopedValueRollback>
#include <QScreen>
#include <QSet>
#include <QSizePolicy>
#include <QSurfaceFormat>
#include <QTimer>
#include <QToolButton>
#include <QWheelEvent>
#include <QWindow>
#include <QtLogging>
#include <QtMath>
#ifdef MITCAD_OCCT_EGL
// OCCT draws through EGL on Linux (mitcad#2031). EGL's headers without
// Xlib's, whose macros (None, Bool, Status) clash with Qt's and OCCT's names.
#ifndef EGL_NO_X11
#define EGL_NO_X11
#endif
#include <EGL/egl.h>
#include <QtGui/qopenglcontext_platform.h>
#if !QT_CONFIG(egl)
#error "OCCT draws through EGL (MITCAD_OCCT_EGL), but this Qt was built without EGL"
#endif
// The view's own EGL context where Qt runs on GLX (mitcad#2292).
#include "framework/GraphicsStart.hpp"
#endif

#include <AIS_AnimationCamera.hxx>
#include <AIS_ColoredShape.hxx>
#include <AIS_RubberBand.hxx>
#include <Aspect_DisplayConnection.hxx>
#include <Aspect_NeutralWindow.hxx>
#include <Aspect_ScrollDelta.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <BRepBndLib.hxx>
#include <BRepGProp_Face.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepTools.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <Bnd_Box.hxx>
#include <ElCLib.hxx>
#include <Extrema_ExtPC.hxx>
#include <GeomAbs_CurveType.hxx>
#include <Graphic3d_ArrayOfPoints.hxx>
#include <Graphic3d_ArrayOfSegments.hxx>
#include <Graphic3d_ArrayOfTriangles.hxx>
#include <Graphic3d_AspectLine3d.hxx>
#include <Graphic3d_AspectMarker3d.hxx>
#include <Graphic3d_AspectFillArea3d.hxx>
#include <Graphic3d_Group.hxx>
#include <Graphic3d_MarkerImage.hxx>
#include <Graphic3d_MaterialAspect.hxx>
#include <Graphic3d_RenderingParams.hxx>
#include <Graphic3d_StereoMode.hxx>
#include <Prs3d_Presentation.hxx>
#include <Prs3d_PresentationShadow.hxx>
#include <PrsMgr_Presentation.hxx>
#include <Graphic3d_StructureManager.hxx>
#include <gp_Pnt2d.hxx>
#include <Graphic3d_TextureParams.hxx>
#include <Graphic3d_TransformPers.hxx>
#include <Image_PixMap.hxx>
#include <IntCurvesFace_Intersector.hxx>
#include <IntCurvesFace_ShapeIntersector.hxx>
#include <ShapeAnalysis_Curve.hxx>
#include <gp_Circ.hxx>
#include <gp_Lin.hxx>
#include <Graphic3d_ZLayerSettings.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Poly_Triangulation.hxx>
#include <Precision.hxx>
#include <Prs3d_IsoAspect.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Compound.hxx>
#include <V3d.hxx>
#include <Prs3d_Drawer.hxx>
#include <Prs3d_LineAspect.hxx>
#include <Prs3d_PointAspect.hxx>
#include <Prs3d_ShadingAspect.hxx>
#include <Quantity_Color.hxx>
#include <Quantity_ColorRGBA.hxx>
#include <Graphic3d_AspectLine3d.hxx>
#include <SelectMgr_SelectingVolumeManager.hxx>
#include <SelectMgr_Selection.hxx>
#include <SelectMgr_SensitiveEntity.hxx>
#include <SelectMgr_ViewerSelector.hxx>
#include <StdSelect_BRepOwner.hxx>
#include <StdSelect_BRepSelectionTool.hxx>
#include <StdSelect_ViewerSelector3d.hxx>
#include <Standard_Failure.hxx>
#include <Standard_NullObject.hxx>
#include <StdPrs_ToolTriangulatedShape.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_TShape.hxx>
#include <V3d_AmbientLight.hxx>
#include <V3d_DirectionalLight.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>

namespace mitcad {
namespace {

// Sees a view's pointer moves before any handler of them: an event filter
// of the application runs before the filters on the view (sketch mode's)
// and the view's own handler. For the timing of pointer moves to the frame
// that shows them (MITCAD_LOG_TIMING, mitcad#2997); made only with timing
// on, and gone with its view.
class PointerMoveWatch final : public QObject {
public:
  PointerMoveWatch(QWidget& view, std::function<void()> moved)
      : QObject(&view), m_view(&view), m_moved(std::move(moved)) {
    QCoreApplication::instance()->installEventFilter(this);
  }

  bool eventFilter(QObject* watched, QEvent* event) override {
    if (watched == m_view && event->type() == QEvent::MouseMove) {
      m_moved();
    }
    return QObject::eventFilter(watched, event);
  }

private:
  const QObject* m_view;
  std::function<void()> m_moved;
};

// The view's colours are roles of the role table (framework/Theme.hpp,
// mitcad#1041), in OCCT's terms; those that differ by the background are
// taken where they are drawn (viewRole with the background's tone).
Quantity_Color viewRole(ColorRole role, bool darkBackground = false) {
  const QColor color = viewColor(role, darkBackground);
  return Quantity_Color(color.redF(), color.greenF(), color.blueF(), Quantity_TOC_sRGB);
}

const Quantity_Color kBodyColor = viewRole(ColorRole::Body);
const Quantity_Color kEdgeColor = viewRole(ColorRole::Edge);
const Quantity_Color kSketchColor = viewRole(ColorRole::SketchFree);
// Fully constrained geometry and centre lines, light and dark (mitcad#253).
const Quantity_Color kConstrainedColor = viewRole(ColorRole::SketchFixed, false);
const Quantity_Color kCenterlineColor = viewRole(ColorRole::SketchCenterline, false);
const Quantity_Color kConstrainedColorDark = viewRole(ColorRole::SketchFixed, true);
const Quantity_Color kCenterlineColorDark = viewRole(ColorRole::SketchCenterline, true);
// The halo under fully constrained geometry and centre lines (mitcad#302):
// a wider line in the opposite tone, so that the line stands out over a
// body's face as well as over the background. Near the background's own
// tone, so that on the empty background the line looks as it did.
const Quantity_Color kSketchHaloDark = viewRole(ColorRole::SketchHalo, true);
const Quantity_Color kSketchHaloLight = viewRole(ColorRole::SketchHalo, false);
constexpr double kSketchLineWidth = 2.0;
// A pixel and a half on each side of the line (mitcad#2034; 2 px before,
// which the view's multisampling softened into a blurred fringe). One pixel
// is too little: the multisampling blends it with the line and the face
// into a mid grey, and mitcad#302's light line over the default body in
// the dark theme loses its dark edge.
constexpr double kSketchHaloWidth = kSketchLineWidth + 3.0;
// The halo of a feature's input lines on a dark background (mitcad#957).
constexpr double kInputLineHaloWidth = 6.0;
// A face darker than this relative luminance (linear light, 0 black to 1
// white) gets the fully constrained curves' halo on a light background
// (mitcad#2034). Their near-black line (SketchFixed, linear 0.08/0.09/0.11:
// luminance about 0.09) has a contrast of (L + 0.05) / (0.09 + 0.05) with
// a face of luminance L; below 0.37 that is less than 3:1, the least a
// line needs to read against what is behind it. The default body
// (luminance about 0.74) has over 5:1.
constexpr double kSketchHaloFaceLuminance = 0.37;

// The relative luminance of an sRGB colour, in linear light.
double relativeLuminance(const QColor& color) {
  const auto linear = [](double c) { return c <= 0.04045 ? c / 12.92 : std::pow((c + 0.055) / 1.055, 2.4); };
  return 0.2126 * linear(color.redF()) + 0.7152 * linear(color.greenF()) + 0.0722 * linear(color.blueF());
}

bool darkSketchFace(const QColor& face) {
  return face.isValid() && relativeLuminance(face) < kSketchHaloFaceLuminance;
}
// The edited sketch through the bodies (mitcad#1762): its curves' and
// points' copies about a third as strong as the entities, the curves
// dashed. OCCT blends in linear light, where an alpha of 0.5 shows about
// as a third of the way from a light face to the curve's colour (the
// overlay's dimensions and symbols, blended by Qt in sRGB, take 0.35).
constexpr double kSketchThroughOpacity = 0.5;
constexpr double kSketchThroughWidth = 2.0;
// The selection through the bodies (mitcad#1956): its lines and balls as
// faint as the sketches' copies, the lines dashed at the sketch copies'
// width; a whole body's faces fainter than its own highlight's.
constexpr double kSelectionThroughOpacity = kSketchThroughOpacity;
constexpr double kSelectionThroughWidth = kSketchThroughWidth;
constexpr float kSelectionThroughFillTransparency = 0.88f;
// The milling outline picks (HighlightDisplay::outline, AF3b P4): edges and
// curves this many logical pixels wider than the Selected line width (Normal
// 4 + 3 = 7), over a rim this much wider again on each side in a darker
// shade of their colour, so that they read as solid lines over a grey face
// and over the plain edges they lie on; their copy through the bodies
// wider and stronger than the selection's.
constexpr double kOutlinePickExtraWidth = 3.0;
constexpr double kOutlinePickRim = 1.5;
constexpr double kOutlinePickThroughWidth = 3.0;
constexpr double kOutlinePickThroughOpacity = 0.85;
// How far toward the camera they are lifted (logical pixels' worth of the
// scene at the camera's centre): more than the rim's half width over a face
// at about 30 degrees to the view, so that the floor and the wall of a
// pocket's inside corner no longer cover half of the line; little enough
// that a line seldom shows through something in front of it.
constexpr double kOutlinePickLift = 12.0;

// An outline pick's colour: the input's hue at full saturation and
// brightness (the default Selection blue #1f7aff becomes #0068ff); a grey
// stays as it is.
QColor outlinePickColor(const QColor& color) {
  const QColor hsv = color.toHsv();
  if (hsv.hsvSaturationF() < 0.2f) {
    return color;
  }
  return QColor::fromHsvF(hsv.hsvHueF(), 1.0f, 1.0f).toRgb();
}
// A feature's input lines on a dark background (mitcad#957): the
// selection blue lightened, over the dark halo, so that it stands out
// (about 4.6:1 against the dark background, where the plain selection
// blue has about 2.6:1). On a light background the lines keep the plain
// selection colour without a halo.
const QColor kInputLineColorDark = viewColor(ColorRole::SelectLine, true);
constexpr double kInputLineWidth = 3.5;
constexpr double kInputLineHiddenWidth = 2.0;
const Quantity_Color kReferenceColor = viewRole(ColorRole::SketchProjected);
const Quantity_Color kConstructionColor = viewRole(ColorRole::SketchConstruction);
const Quantity_Color kPreviewColor = viewRole(ColorRole::PreviewAdd);
const Quantity_Color kCutPreviewColor = viewRole(ColorRole::PreviewRemove);
// A cut's consumed tool body where it is drawn as a tool (mitcad#6251).
const Quantity_Color kCutToolColor = viewRole(ColorRole::HiddenEdge);
// The outline of a cut's whole tool, over the bodies (mitcad#6251).
constexpr double kCutReachOpacity = 0.7;
const Quantity_Color kPreviewPieceColor = viewRole(ColorRole::PreviewPiece);
const Quantity_Color kPreviewPartColor = viewRole(ColorRole::PreviewPart);
// The pieces' second tone and the joining parts nearly opaque, so that
// their colours hold over a light background (mitcad#2691).
constexpr float kPreviewPieceTransparency = 0.2f;
constexpr float kPreviewPartTransparency = 0.3f;
// A ghost (BodyDisplay::Style::Ghost): a body outside the active component,
// or every body in the Translucent style (mitcad#3256).
constexpr double kGhostTransparency = 0.8;
// A split's extended tool (mitcad#712): the orange of the panel's second
// selection input, the splitting tool's.
const Quantity_Color kExtendedToolColor = viewRole(ColorRole::ExtendedTool);
const Quantity_Color kPlaneColor = viewRole(ColorRole::DatumPlane);
const Quantity_Color kAxisColor = viewRole(ColorRole::DatumAxis);
const Quantity_Color kHiddenEdgeColor = viewRole(ColorRole::HiddenEdge);
// Section Analysis' caps of the root component: a colour bodies seldom have.
const QColor kCapColor = viewColor(ColorRole::SectionCap, false);
constexpr double kHatchWidth = 1.5;
// The section's order in depth (mitcad#784). What lies in the cut plane
// comes in three layers at the same depth: a sketch's curves and points on
// it (Hide Above Sketch, depth-tested lines and markers, which OpenGL's
// polygon offset does not move), the caps, and the cut bodies' own faces
// under them (the same triangles). The caps go just behind the plane and
// the cut bodies' faces behind the caps, so that the sketch is always in
// front of both: units (the depth buffer's resolution) for a plane face on,
// a factor of the faces' depth slope for one seen at an angle, large enough
// for the pixels of a 2 px line, its 6 px halo and a point's marker beside
// the line's or the marker's centre, whose depth they take. The cut bodies'
// faces take the caps' factor (the same plane, the same slope) and more
// units. Geometry beyond the plane still hides the sketch: these are a few
// units of depth, not a distance.
constexpr float kSectionOffsetFactor = 4.0f;
constexpr float kSectionCapOffsetUnits = 2.0f;
constexpr float kSectionedBodyOffsetUnits = 6.0f;
// Cosmetic threads' rings: darker than the body, lighter than its edges.
const Quantity_Color kThreadColor = viewRole(ColorRole::Thread);
// The build volume's lines (mitcad#640): a muted blue.
const Quantity_Color kBuildVolumeColor = viewRole(ColorRole::BuildVolume);

// A left press that moves further than this is a window selection.
constexpr double kDragPixels = 4.0;
// Whether a body edge is in sight (mitcad#217): a face nearer the eye than
// this (mm, the geometric tolerance of the imports) hides the point of the
// edge; the faces that meet at the edge pass through it.
constexpr double kOcclusionTolerance = 0.01;
// Points along an edge that a window classifies, its ends left out.
constexpr int kSightSamples = 32;
// The orientation cube's corner of the view and its centre's distance from the
// corner are OcctViewer::cubeAreaSize and cubeOffset (widget pixels at the
// cube's size; the cube itself is drawn in device pixels and scaled by the
// device pixel ratio, see applyDevicePixelRatio).
// A press on the cube orbits the view (Aspect_VKeyFlags of its own, which
// no key gives), an orbit like every other: it goes on past the edge of the
// screen (wrapOrbitCursor, view/OrbitWrap.hpp), with the pointer hidden until
// the release puts it back on the cube (hideCubeDragPointer, mitcad#4234).
constexpr Aspect_VKeyFlags kCubeDrag = Aspect_VKeyFlags_META;
constexpr Aspect_VKeyFlags kF4Drag = Aspect_VKeyFlags_META | Aspect_VKeyFlags_ALT;
// Ctrl+Shift with a click or a window (mitcad#217: add and widen at once).
constexpr Aspect_VKeyFlags kCtrlShift = Aspect_VKeyFlags_CTRL | Aspect_VKeyFlags_SHIFT;
// A trackpad's scroll goes to the view as a drag of the left button with keys
// of their own, as for the cube, so that it pans and orbits the way a mouse
// drag does.
constexpr Aspect_VKeyFlags kScrollPan = Aspect_VKeyFlags_META | Aspect_VKeyFlags_SHIFT;
constexpr Aspect_VKeyFlags kScrollOrbit = Aspect_VKeyFlags_META | Aspect_VKeyFlags_CTRL;
// A pointer move with every button up and the keys of a Pointer move row
// held (mitcad#2784) goes to the view the same way, with keys of its own
// for each action.
constexpr Aspect_VKeyFlags kMovePan = Aspect_VKeyFlags_META | Aspect_VKeyFlags_SHIFT | Aspect_VKeyFlags_CTRL;
constexpr Aspect_VKeyFlags kMoveOrbit = Aspect_VKeyFlags_META | Aspect_VKeyFlags_CTRL | Aspect_VKeyFlags_ALT;
constexpr Aspect_VKeyFlags kMoveZoom = Aspect_VKeyFlags_META | Aspect_VKeyFlags_SHIFT | Aspect_VKeyFlags_ALT;
// The middle button's drag after a tap of the right one while it was held
// (mitcad#3138, NavigationInput::MiddleRightTap): the middle button with a
// flag of its own, which no key gives (the flags above go with the left
// button only).
constexpr Aspect_VKeyFlags kMiddleTap = Aspect_VKeyFlags_META;
// The left and the right button's drag together (mitcad#3864,
// NavigationInput::LeftRightButtons): both buttons with a flag of their
// own, which no key gives and no selection scheme has, so that both
// buttons held without the gesture stay bound to nothing as before, and
// its still press and release selects nothing.
constexpr Aspect_VKeyFlags kLeftRightDrag = Aspect_VKeyFlags_MENU;
constexpr Aspect_VKeyMouse kLeftRightButtons = Aspect_VKeyMouse_LeftButton | Aspect_VKeyMouse_RightButton;

Aspect_VKeyFlags pointerMoveFlags(NavigationAction action) {
  return action == NavigationAction::Orbit ? kMoveOrbit : action == NavigationAction::Zoom ? kMoveZoom : kMovePan;
}

// An action as the log names it.
QString navigationActionName(NavigationAction action) {
  switch (action) {
  case NavigationAction::Orbit: return QStringLiteral("orbit");
  case NavigationAction::Pan: return QStringLiteral("pan");
  case NavigationAction::Zoom: return QStringLiteral("zoom");
  case NavigationAction::None: break;
  }
  return QStringLiteral("none");
}
// A scroll that pauses this long ends its drag (ms).
constexpr int kScrollEndMilliseconds = 150;
// A trackpad orbit's drag follows its scroll with this time constant (ms):
// a scroll step turns the view over a few frames instead of in one, which
// a step of a whole point already shows on a model far from the orbit's
// centre. A step takes at most one frame's time (ms), so that a scroll
// after a pause starts gliding too, and at least a quarter of that, so that
// a scroll event and a frame right after it still move the view.
constexpr double kScrollGlideMilliseconds = 35.0;
constexpr double kScrollGlideFrameMilliseconds = 16.0;
constexpr double kScrollGlideMinMilliseconds = 4.0;
// A trackpad orbit that begins this soon (ms) after the last one ended, with
// the cursor where it was, turns about the same point (trackpadScroll).
constexpr qint64 kScrollPivotKeepMilliseconds = 500;
// An orbit has no momentum (trackpadScroll): macOS's after an orbit's end
// lasts up to this long (ms), and Qt sends its start as a new scroll this
// soon (ms, by the events' own times: drawing a frame between them does not
// count) after the end at the latest.
constexpr qint64 kScrollMomentumMilliseconds = 3000;
constexpr quint64 kScrollMomentumBeginMilliseconds = 50;
// The zoom steps (what a wheel notch of 15 gives, about 15 %) of a pixel of
// scrolling with Shift or Ctrl, and of 1.0 of a pinch's magnification
// (AIS_ViewController zooms by 1 + steps / 100).
constexpr double kScrollZoomPerPixel = 0.15;
constexpr double kPinchZoomSteps = 100.0;
// Qt's rotation gestures count degrees clockwise (the view turns with the
// fingers); flip this where a Qt version counts the other way.
constexpr double kRollDirection = 1.0;
// How long the camera must keep still before it is logged (ms).
constexpr int kRestMilliseconds = 250;
// Whether a live window resize draws without multisampling (mitcad#2967,
// view/LiveResize.hpp): nowhere, as up to 0.80.0 (mitcad#2874). From 0.81.0
// on, Windows drew a resize's steps without samples and with four again
// once the size rested; on computers with Intel UHD/HD 620 or 630 alone,
// 0.80.0 drew while 0.81.0 and later left the window white, black or on the
// Start page after the first resize (the maximize at the start, the Start
// page left), although the logs said every frame was presented.
constexpr bool kLiveResizeWithoutSamples = false;
// The same, unless MITCAD_DIAG_LIVE_RESIZE_SAMPLES keeps the samples for a
// diagnosis (platform/PresentDiagnostics.hpp, mitcad#2874).
bool liveResizeWithoutSamples() {
  static const bool keep = present::diagSwitch("LIVE_RESIZE_SAMPLES");
  return kLiveResizeWithoutSamples && !keep;
}
// What moves the camera in a navigation's frame, for its timing
// (mitcad#2967, view/NavigationTiming.hpp): the mouse's gesture, else a
// camera animation or View › Turntable's turn, else nothing named (a wheel
// step, a key, a 3D mouse).
unsigned navigationTimingKind(AIS_MouseGesture gesture, bool animating, bool turning) {
  switch (gesture) {
  case AIS_MouseGesture_RotateOrbit:
  case AIS_MouseGesture_RotateView:
    return mitcad::NavigationTiming::Orbit;
  case AIS_MouseGesture_Pan:
    return mitcad::NavigationTiming::Pan;
  case AIS_MouseGesture_Zoom:
  case AIS_MouseGesture_ZoomVertical:
  case AIS_MouseGesture_ZoomWindow:
    return mitcad::NavigationTiming::Zoom;
  default:
    break;
  }
  if (animating) {
    return mitcad::NavigationTiming::Animation;
  }
  return turning ? mitcad::NavigationTiming::Turntable : mitcad::NavigationTiming::None;
}
// MITCAD_DIAG_NO_VIEW_GL: the view never attaches OCCT and only clears its
// framebuffer; MITCAD_DIAG_GL_FINISH: each frame is drawn to the end
// (glFinish) before Qt composes the window with it (mitcad#2874).
bool diagNoViewGl() {
  static const bool on = present::diagSwitch("NO_VIEW_GL");
  return on;
}
bool diagGlFinish() {
  static const bool on = present::diagSwitch("GL_FINISH");
  return on;
}
// MITCAD_DIAG_NO_REDRAW: OCCT attaches and follows the view's size, but
// never draws (handleViewRedraw); MITCAD_DIAG_NO_FBO_RESIZE: OCCT keeps the
// size it attached at, so it never makes its framebuffers again for a new
// size (paintView); MITCAD_DIAG_NO_CAM_LAYER: the CAM work zeros' layer is
// not an immediate one (mitcad#2874).
bool diagNoRedraw() {
  static const bool on = present::diagSwitch("NO_REDRAW");
  return on;
}
bool diagNoFboResize() {
  static const bool on = present::diagSwitch("NO_FBO_RESIZE");
  return on;
}
// After a release, when the navigation ends at the latest if no frame is
// drawn (ms).
constexpr int kReleaseFrameMilliseconds = 100;

// The cube's place: its centre's distance (`offset` widget pixels, from
// the corner's two edges inwards) from the view's `corner` in device
// pixels (OcctViewer::applyCubePlacement: the upper right less the cube
// insets at the default place; the place's anchor corner otherwise,
// mitcad#3347, so that OCCT keeps the cube there during a live resize).
// Drawn and picked orthographic also in a perspective or
// stereo view (mitcad#766), in each of the cube's projections: its own
// perspective is made on its geometry, centred on its middle (mitcad#774;
// Follow the View too, mitcad#2641: the view's perspective would show it
// from the view's middle, off its own axis).
occ::handle<Graphic3d_TransformPers> cubePersistence(qreal ratio, Aspect_TypeOfTriedronPosition corner,
                                                     const QPoint& offset) {
  const NCollection_Vec2<int> pixels(qRound(offset.x() * ratio), qRound(offset.y() * ratio));
  return new Graphic3d_TransformPers(Graphic3d_TMF_TriedronPers | Graphic3d_TMF_OrthoPers, corner, pixels);
}

// The camera math of the buttons that turn the view (mitcad#773). OCCT's
// gp_Dir constructors and gp_Dir::Crossed throw Standard_ConstructionError
// for a null result: inline in this code, while OCCT's own libraries are
// built without those checks and go on with a direction that is no number.
// An exception out of a button's slot ended the application, so these never
// throw: a cross of parallel directions is nothing, a direction across
// another is made from the model's axes when the wanted one lies along it.
bool isFinite(const gp_XYZ& v) { return std::isfinite(v.X()) && std::isfinite(v.Y()) && std::isfinite(v.Z()); }

std::optional<gp_Dir> crossedDir(const gp_Dir& a, const gp_Dir& b) {
  const gp_XYZ cross = a.XYZ().Crossed(b.XYZ());
  const double length = cross.Modulus();
  if (!std::isfinite(length) || length <= 1e-9) {
    return std::nullopt;
  }
  return gp_Dir(cross.X() / length, cross.Y() / length, cross.Z() / length);
}

// The model axis nearest a direction: its largest component's (Z for a
// direction that is no number).
gp_Dir nearestAxis(const gp_XYZ& d) {
  const double x = std::abs(d.X());
  const double y = std::abs(d.Y());
  const double z = std::abs(d.Z());
  if (x >= y && x >= z) {
    return gp_Dir(d.X() < 0.0 ? -1.0 : 1.0, 0.0, 0.0);
  }
  if (y >= z) {
    return gp_Dir(0.0, d.Y() < 0.0 ? -1.0 : 1.0, 0.0);
  }
  return gp_Dir(0.0, 0.0, d.Z() < 0.0 ? -1.0 : 1.0);
}

// `wanted` made square to the unit `direction`; where it lies along the
// direction (or is no number), the model's Z made so, or Y when the
// direction lies along Z.
gp_Dir upAcross(const gp_Dir& direction, const gp_XYZ& wanted) {
  const gp_XYZ d = direction.XYZ();
  gp_XYZ across = wanted - d * wanted.Dot(d);
  double length = across.Modulus();
  if (!std::isfinite(length) || length <= 1e-9) {
    const gp_XYZ fallback = std::abs(d.Z()) < 0.9 ? gp_XYZ(0.0, 0.0, 1.0) : gp_XYZ(0.0, 1.0, 0.0);
    across = fallback - d * fallback.Dot(d);
    length = across.Modulus();
  }
  return gp_Dir(across.X() / length, across.Y() / length, across.Z() / length);
}

// How far the eye goes from the centre for a turn whose camera has no
// usable distance (mm; a fit follows).
constexpr double kTurnDistance = 1000.0;

// How far a turn about `centre` puts the eye from it: the camera's
// distance, unless it is no number or too short for the direction from the
// eye to the centre to come out to the last digits; OCCT keeps the old
// direction for an eye on the centre. An orthographic fit makes the
// distance the depth of the fitted box, none for a flat one seen face on (a
// sketch seen square on), and entering a sketch afterwards kept the old,
// oblique direction (mitcad#1009).
bool turnsAt(double distance, const gp_Pnt& centre) {
  const double shortest = std::max(Precision::Confusion(), 1e-6 * centre.XYZ().Modulus());
  return std::isfinite(distance) && distance > shortest;
}

double turnDistance(double distance, const gp_Pnt& centre) {
  return turnsAt(distance, centre) ? distance : std::max(kTurnDistance, 1e-3 * centre.XYZ().Modulus());
}

// After a fit: an orthographic camera's eye kept off its centre (see
// turnDistance), which shows the same; the orbits, the 3D mouse and the
// turns all need a direction from the eye to the centre (mitcad#1009).
void keepEyeOffCentre(Graphic3d_Camera& camera) {
  if (camera.IsOrthographic() && isFinite(camera.Center().XYZ()) && !turnsAt(camera.Distance(), camera.Center())) {
    camera.SetDistance(turnDistance(camera.Distance(), camera.Center()));
  }
}

// Turns `camera` to look along `direction` with `up` upwards, about its
// centre. OCCT turns the camera only for an eye away from the centre: a
// camera whose centre or distance is no number, or whose eye reached its
// centre, would keep its old direction, and an up along that direction
// makes no view (mitcad#773). Such a camera turns about the origin from a
// distance of its own, and the up direction is made square to the new
// direction. With `keepHeight` (a turn onto a face that keeps the zoom,
// mitcad#2684) it shows the height it showed at the target before, also
// where the distance changed.
void aimCamera(Graphic3d_Camera& camera, const gp_Dir& direction, const gp_Dir& up, bool keepHeight) {
  const double height = camera.ViewDimensions().Y();
  gp_Pnt center = camera.Center();
  if (!isFinite(center.XYZ())) {
    center = gp_Pnt(0.0, 0.0, 0.0);
  }
  const double distance = turnDistance(camera.Distance(), center);
  camera.SetEyeAndCenter(center.Translated(gp_Vec(direction) * -distance), center);
  camera.SetUp(upAcross(direction, up.XYZ()));
  camera.OrthogonalizeUp();
  if (keepHeight && std::isfinite(height) && height > 0.0 &&
      std::abs(camera.ViewDimensions().Y() - height) > 1e-12 * height) {
    setVisibleHeight(camera, height);
  }
}
// The share of the view's height the origin planes' box takes when the view
// frames the origin (a new design, a fit with nothing shown; mitcad#1000):
// about what a fit into the floating cards' free area gives in a window
// some 1500 pixels wide, but the same at any size, so that a new design's
// origin looks the same however large the window is.
constexpr double kOriginShare = 0.7;

// "1480x900", the view's size in the log lines of mitcad#1000.
QString viewSizeText(const QWidget& view) { return QStringLiteral("%1x%2").arg(view.width()).arg(view.height()); }

// The icon of a cube arrow by its id.
QString arrowIconName(const QString& id) {
  const bool roll = id == QStringLiteral("cw") || id == QStringLiteral("ccw");
  return (roll ? QStringLiteral("view-roll-") : QStringLiteral("view-arrow-")) + id;
}

// The SF Symbol that stands for a button over the view, by the id of the
// cube arrow ("home" for the home button).
QString overlaySymbol(const QString& id) {
  static const std::pair<const char*, const char*> symbols[] = {
      {"home", "house"},         {"up", "chevron.up"},      {"down", "chevron.down"},
      {"left", "chevron.left"},  {"right", "chevron.right"}, {"cw", "arrow.clockwise"},
      {"ccw", "arrow.counterclockwise"}};
  for (const auto& [name, symbol] : symbols) {
    if (id == QLatin1String(name)) {
      return QString::fromLatin1(symbol);
    }
  }
  return {};
}

// A small round button over the view in the material of the floating
// cards: a translucent fill, a hairline border and a soft shadow; the icon
// is drawn by the tool button.
class GlassButton : public QToolButton {
public:
  explicit GlassButton(QWidget* parent) : QToolButton(parent) {
    setAutoRaise(true);
    setAttribute(Qt::WA_Hover);
  }

protected:
  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    const QRectF circle = QRectF(rect()).adjusted(2, 1.5, -2, -2.5);
    painter.setPen(Qt::NoPen);
    painter.setBrush(mitcad::cardShadowColor());
    painter.drawEllipse(circle.translated(0, 1));
    QColor fill = mitcad::cardFillColor(palette());
    painter.setBrush(fill);
    painter.drawEllipse(circle);
    if (isDown() || underMouse()) {
      QColor tint = mitcad::accentColor(palette());
      tint.setAlphaF(isDown() ? 0.35 : 0.16);
      painter.setBrush(tint);
      painter.drawEllipse(circle);
    }
    painter.setPen(QPen(mitcad::cardBorderColor(palette()), 1.0));
    painter.setBrush(Qt::NoBrush);
    painter.drawEllipse(circle);
    const QSize size = iconSize();
    const QPixmap pixmap = icon().pixmap(size, devicePixelRatioF(), isEnabled() ? QIcon::Normal : QIcon::Disabled);
    painter.drawPixmap(QPointF(circle.center() - QPointF(size.width() / 2.0, size.height() / 2.0)), pixmap);
  }
};

// The buttons over the view: round glass ones on the floating chrome.
QToolButton* makeOverlayButton(QWidget* parent) {
  if (chromeStyle() == ChromeStyle::Floating) {
    return new GlassButton(parent);
  }
  return new QToolButton(parent);
}

// The icon of a button over the view: on the floating chrome an SF Symbol
// where the system has it (drawn in the palette's colours, on the glass
// button), else the icon of the file, which follows the view's background.
QIcon overlayIcon(const QString& id, IconBackdrop backdrop) {
  // The corner's handle (mitcad#3347): its six dots, drawn by MitCad on
  // every platform (no system symbol stands for it).
  if (id == QLatin1String("grip")) {
    return themeIcon(QStringLiteral("cube-grip"), backdrop);
  }
  // The Pan and Zoom controls (mitcad#3794): MitCad's own hand and
  // magnifier on every platform.
  if (id == QLatin1String("pan") || id == QLatin1String("zoom")) {
    return themeIcon(QStringLiteral("view-") + id, backdrop);
  }
  const QString file = id == QLatin1String("home") ? QStringLiteral("home") : arrowIconName(id);
  const QIcon fallback = themeIcon(file, backdrop);
  if (chromeStyle() != ChromeStyle::Floating) {
    return fallback;
  }
  return mitcad::mac::symbolIcon(overlaySymbol(id), fallback);
}

Quantity_Color occtColor(const QColor& color) {
  return Quantity_Color(color.redF(), color.greenF(), color.blueF(), Quantity_TOC_sRGB);
}

// An OCCT colour as Qt's, for the log ("#1f7aff").
QColor qtColor(const Quantity_Color& color) {
  double r = 0.0;
  double g = 0.0;
  double b = 0.0;
  color.Values(r, g, b, Quantity_TOC_sRGB);
  return QColor::fromRgbF(static_cast<float>(std::clamp(r, 0.0, 1.0)), static_cast<float>(std::clamp(g, 0.0, 1.0)),
                          static_cast<float>(std::clamp(b, 0.0, 1.0)));
}

// How far a line, point or plane outside the active component (mitcad#420)
// is faded towards the background, and how see-through its faces are.
constexpr double kInactiveFade = 0.65;
// How far a sketch shown only for a command (mitcad#546) is faded: a
// little, so it reads as the same sketch that hides again.
constexpr double kTemporaryFade = 0.3;
constexpr double kInactivePlaneTransparency = 0.9;
constexpr double kInactiveProfileTransparency = 0.85;
// How see-through a transparent body's faces are (mitcad#1093) is
// Preferences' Default transparency (mitcad#3250, m_transparentLevel): 75 %
// by default, faint, a little less than a command's ghost (0.8), as its
// edges carry its shape.

// A colour faded most of the way to `paper` (the background's middle):
// pale, but still its own hue.
Quantity_Color inactiveColor(const Quantity_Color& color, const QColor& paper, double fade = kInactiveFade) {
  double r = 0.0;
  double g = 0.0;
  double b = 0.0;
  color.Values(r, g, b, Quantity_TOC_sRGB);
  const auto towards = [fade](double from, double to) { return from + (to - from) * fade; };
  return Quantity_Color(towards(r, paper.redF()), towards(g, paper.greenF()), towards(b, paper.blueF()),
                        Quantity_TOC_sRGB);
}

// The hatch's colour on a cap of `color` (mitcad#382): a darker shade of the
// cap's own, lighter than it instead when it is dark already.
QColor capHatchColor(const QColor& color) {
  float h = 0.0f;
  float s = 0.0f;
  float v = 0.0f;
  color.getHsvF(&h, &s, &v);
  v = v > 0.45f ? v * 0.45f : std::min(1.0f, v * 0.45f + 0.55f);
  return QColor::fromHsvF(std::max(h, 0.0f), std::min(1.0f, s * 1.1f), v);
}

// The layout grid's colours over a background: lighter on a dark one,
// darker on a light one, the major lines twice as far from it as the minor
// ones (13 and 24 percent of the way to white).
void setGridColors(LayoutGrid& grid, const QColor& background) {
  const float target = background.lightnessF() < 0.5f ? 1.0f : 0.0f;
  const auto mix = [&](float amount) {
    const auto towards = [&](float from) { return from + (target - from) * amount; };
    return occtColor(QColor::fromRgbF(towards(background.redF()), towards(background.greenF()),
                                      towards(background.blueF())));
  };
  grid.setColors(mix(0.13f), mix(0.24f));
}

// Wraps the framebuffer object Qt binds for paintGL() so that OCCT renders
// into it, with sRGB output enabled.
class QtFrameBuffer : public OpenGl_FrameBuffer {
  DEFINE_STANDARD_RTTI_INLINE(QtFrameBuffer, OpenGl_FrameBuffer)

public:
  void BindBuffer(const occ::handle<OpenGl_Context>& context) override {
    OpenGl_FrameBuffer::BindBuffer(context);
    context->SetFrameBufferSRGB(true, false);
  }

  void BindDrawBuffer(const occ::handle<OpenGl_Context>& context) override {
    OpenGl_FrameBuffer::BindDrawBuffer(context);
    context->SetFrameBufferSRGB(true, false);
  }

  void BindReadBuffer(const occ::handle<OpenGl_Context>& context) override {
    OpenGl_FrameBuffer::BindReadBuffer(context);
  }
};

#ifdef MITCAD_OCCT_EGL
// OCCT's driver over Qt's own EGL context (mitcad#2031). A view attaches
// to an existing context only when the driver names that very context
// (OpenGl_Window). OpenGl_GraphicDriver::InitEglContext would release
// every view's resources first and choose a configuration of its own,
// with which OCCT makes a pbuffer where Qt's context has no surface (Qt's
// offscreen surface is surfaceless on Mesa), and pbuffers are missing on
// some Wayland drivers. Without a configuration OCCT draws surfaceless as
// Qt does, into the framebuffer paintGL() wraps.
class QtEglGraphicDriver : public BodyStencilDriver {
public:
  explicit QtEglGraphicDriver(const occ::handle<Aspect_DisplayConnection>& display)
      : BodyStencilDriver(display, false) {}

  void useEglContext(void* display, void* context) {
    myEglDisplay = static_cast<Aspect_Display>(display);
    myEglContext = static_cast<Aspect_RenderingContext>(context);
    myEglConfig = nullptr;
  }
};
#endif

// The view's default framebuffer, wrapping the one Qt bound for paintGL().
// A framebuffer OCCT made itself (a surfaceless EGL view's) is replaced and
// released. Null when Qt has none bound.
occ::handle<OpenGl_FrameBuffer> wrapQtFramebuffer(const occ::handle<OpenGl_Context>& gl) {
  occ::handle<OpenGl_FrameBuffer> framebuffer = occ::handle<QtFrameBuffer>::DownCast(gl->DefaultFrameBuffer());
  if (framebuffer.IsNull()) {
    framebuffer = new QtFrameBuffer();
    const occ::handle<OpenGl_FrameBuffer> previous = gl->SetDefaultFrameBuffer(framebuffer);
    if (!previous.IsNull()) {
      previous->Release(gl.get());
    }
  }
  if (!framebuffer->InitWrapper(gl)) {
    return occ::handle<OpenGl_FrameBuffer>();
  }
  return framebuffer;
}

#ifndef GL_TEXTURE_WIDTH
#define GL_TEXTURE_WIDTH 0x1000
#endif
#ifndef GL_TEXTURE_HEIGHT
#define GL_TEXTURE_HEIGHT 0x1001
#endif

// The size of the colour attachment of the framebuffer bound in Qt's
// current context (the one Qt made for paintGL(), mitcad#2975), read from
// OpenGL: a renderbuffer's or a 2D texture's. Empty when it cannot be read.
// The renderbuffer and texture bindings are restored.
QSize boundFramebufferSize(QOpenGLContext& qt) {
  QOpenGLFunctions* gl = qt.functions();
  GLint type = GL_NONE;
  GLint name = 0;
  gl->glGetFramebufferAttachmentParameteriv(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0,
                                            GL_FRAMEBUFFER_ATTACHMENT_OBJECT_TYPE, &type);
  if (type != GL_RENDERBUFFER && type != GL_TEXTURE) {
    return {};
  }
  gl->glGetFramebufferAttachmentParameteriv(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0,
                                            GL_FRAMEBUFFER_ATTACHMENT_OBJECT_NAME, &name);
  if (name <= 0) {
    return {};
  }
  GLint width = 0;
  GLint height = 0;
  if (type == GL_RENDERBUFFER) {
    GLint previous = 0;
    gl->glGetIntegerv(GL_RENDERBUFFER_BINDING, &previous);
    gl->glBindRenderbuffer(GL_RENDERBUFFER, static_cast<GLuint>(name));
    gl->glGetRenderbufferParameteriv(GL_RENDERBUFFER, GL_RENDERBUFFER_WIDTH, &width);
    gl->glGetRenderbufferParameteriv(GL_RENDERBUFFER, GL_RENDERBUFFER_HEIGHT, &height);
    gl->glBindRenderbuffer(GL_RENDERBUFFER, static_cast<GLuint>(previous));
  } else {
    // QOpenGLWidget's framebuffer object has a 2D texture without
    // multisampling (a multisampled one has a renderbuffer).
    GLint previous = 0;
    gl->glGetIntegerv(GL_TEXTURE_BINDING_2D, &previous);
    gl->glBindTexture(GL_TEXTURE_2D, static_cast<GLuint>(name));
    QOpenGLExtraFunctions* extra = qt.extraFunctions();
    extra->glGetTexLevelParameteriv(GL_TEXTURE_2D, 0, GL_TEXTURE_WIDTH, &width);
    extra->glGetTexLevelParameteriv(GL_TEXTURE_2D, 0, GL_TEXTURE_HEIGHT, &height);
    gl->glBindTexture(GL_TEXTURE_2D, static_cast<GLuint>(previous));
  }
  if (width <= 0 || height <= 0) {
    return {};
  }
  return QSize(width, height);
}

occ::handle<OpenGl_Context> glContextOf(const occ::handle<V3d_View>& view) {
  const occ::handle<OpenGl_View> glView = occ::handle<OpenGl_View>::DownCast(view->View());
  return glView->GlWindow()->GetGlContext();
}

void logGlBinding(const char* phase, const OcctViewer* viewer, const occ::handle<OpenGl_Context>& gl) {
  if (qEnvironmentVariableIsEmpty("MITCAD_LOG_GL_BINDINGS")) return;
  const occ::handle<OpenGl_ShaderManager> shaders = gl.IsNull() ? occ::handle<OpenGl_ShaderManager>() : gl->ShaderManager();
  qInfo().nospace() << "Viewport GL binding " << phase
      << ": viewer=" << static_cast<const void*>(viewer)
      << " qt=" << static_cast<const void*>(viewer->context())
      << " current=" << static_cast<const void*>(QOpenGLContext::currentContext())
      << " occt=" << static_cast<const void*>(gl.get())
      << " shaders=" << static_cast<const void*>(shaders.get())
      << " owns=" << (!shaders.IsNull() && shaders->IsSameContext(gl.get()));
}

Aspect_VKeyMouse toVKeyMouse(Qt::MouseButtons buttons) {
  Aspect_VKeyMouse result = Aspect_VKeyMouse_NONE;
  if (buttons & Qt::LeftButton) {
    result |= Aspect_VKeyMouse_LeftButton;
  }
  if (buttons & Qt::MiddleButton) {
    result |= Aspect_VKeyMouse_MiddleButton;
  }
  if (buttons & Qt::RightButton) {
    result |= Aspect_VKeyMouse_RightButton;
  }
  return result;
}

Aspect_VKeyFlags toVKeyFlags(Qt::KeyboardModifiers modifiers) {
  Aspect_VKeyFlags result = Aspect_VKeyFlags_NONE;
  if (modifiers & Qt::ShiftModifier) {
    result |= Aspect_VKeyFlags_SHIFT;
  }
  if (modifiers & Qt::ControlModifier) {
    result |= Aspect_VKeyFlags_CTRL;
  }
  if (modifiers & Qt::AltModifier) {
    result |= Aspect_VKeyFlags_ALT;
  }
  return result;
}

// A touchpad's scroll on Linux's xcb platform (GitHub mitcad/Mitcad#381):
// libinput gives a two-finger scroll as wheel steps, with no phase and no
// pixel deltas, so only its device tells it from a wheel. Never guessed
// from the steps' size: high-resolution and free-spinning mouse wheels send
// partial notches too, and they zoom.
bool isXcbTouchpadScroll(const QWheelEvent* event) {
  static const bool xcb = QGuiApplication::platformName() == QLatin1String("xcb");
  const QPointingDevice* device = event->pointingDevice();
  return xcb && device != nullptr && device->type() == QInputDevice::DeviceType::TouchPad;
}

// A scroll of a trackpad or of a Magic Mouse: continuous, so with a phase or
// pixel deltas, or from a touchpad on xcb. A mouse wheel has none of these.
bool isTrackpadScroll(const QWheelEvent* event) {
  return event->phase() != Qt::NoScrollPhase || !event->pixelDelta().isNull() || isXcbTouchpadScroll(event);
}

// What says that a scroll is a touchpad's two-finger scroll where the
// default mapping pans only a recognized one (mitcad#3794,
// view/Navigation.hpp, recognizedTouchpadScroll): its phase, its device,
// or, on Windows, two fingers on the precision touchpad as it comes (asked
// once per scroll event: the touchpad's watch counts the answers).
TouchpadScrollEvidence touchpadScrollEvidence(const QWheelEvent* event) {
  TouchpadScrollEvidence evidence;
  evidence.phase = event->phase() != Qt::NoScrollPhase;
  const QPointingDevice* device = event->pointingDevice();
  evidence.touchpadDevice = device != nullptr && device->type() == QInputDevice::DeviceType::TouchPad;
  evidence.twoFingers = !evidence.phase && !evidence.touchpadDevice && precisionTouchpadTwoFingerScroll();
  return evidence;
}

// How far a scroll moved the content, in pixels of the widget.
QPointF scrollPixels(const QWheelEvent* event) {
  QPointF pixels = !event->pixelDelta().isNull() ? QPointF(event->pixelDelta())
                                                 : QPointF(event->angleDelta()) / 6.0; // a notch (120): ~20 px
#ifdef Q_OS_MACOS
  // Cocoa cuts a trackpad's fractional deltas to whole points in
  // pixelDelta, and a slow scroll's to none; its angleDelta is the same
  // delta at 2 per point, which keeps the half points.
  if (event->phase() != Qt::NoScrollPhase && !event->angleDelta().isNull()) {
    pixels = QPointF(event->angleDelta()) / 2.0;
  }
#endif
  // xcb and Wayland swap a scroll's axes while Alt is held (a wheel then
  // scrolls sideways); a touchpad's fingers keep their own directions, so
  // Alt + scroll orbits the way they move (GitHub mitcad/Mitcad#381, #662).
  static const QString platform = QGuiApplication::platformName();
  const QPointingDevice* device = event->pointingDevice();
  const bool touchpad = device != nullptr && device->type() == QInputDevice::DeviceType::TouchPad;
  if (trackpadScrollAxesSwapped(platform, event->modifiers(), touchpad, !event->pixelDelta().isNull())) {
    pixels = pixels.transposed();
  }
  return pixels;
}

NCollection_Vec2<int> devicePixel(const QPointF& point) {
  return NCollection_Vec2<int>(qRound(point.x()), qRound(point.y()));
}

QString surfaceType(const TopoDS_Shape& face) {
  TopLoc_Location location;
  if (BRep_Tool::Surface(TopoDS::Face(face), location).IsNull()) {
    return QStringLiteral("mesh"); // a mesh body's triangles (mitcad#399)
  }
  // (Without the face's bounds, which take the longest on a face with many
  // or freeform edges and do not change the type.)
  switch (BRepAdaptor_Surface(TopoDS::Face(face), false).GetType()) {
  case GeomAbs_Plane:
    return QStringLiteral("plane");
  case GeomAbs_Cylinder:
    return QStringLiteral("cylinder");
  case GeomAbs_Cone:
    return QStringLiteral("cone");
  case GeomAbs_Sphere:
    return QStringLiteral("sphere");
  case GeomAbs_Torus:
    return QStringLiteral("torus");
  default: {
    // A planar spline (a sheet body's wall, an imported face) is a plane,
    // as the model reads it (mitcad#1537), and a spline within 1e-6 mm of a
    // cylinder (a hole in a sheet body's flange) a cylinder (mitcad#1855).
    const char* kind = geometry::analytic_kind(TopoDS::Face(face));
    return kind != nullptr ? QString::fromLatin1(kind) : QStringLiteral("other");
  }
  }
}

QString curveType(const TopoDS_Shape& edge) {
  switch (BRepAdaptor_Curve(TopoDS::Edge(edge)).GetType()) {
  case GeomAbs_Line:
    return QStringLiteral("line");
  case GeomAbs_Circle:
    return QStringLiteral("circle");
  case GeomAbs_Ellipse:
    return QStringLiteral("ellipse");
  default:
    // A straight spline (a sheet body's edge, an imported line) is a line,
    // as the model reads it (mitcad#1537), and a round one a circle
    // (mitcad#1855).
    if (geometry::is_straight(TopoDS::Edge(edge))) {
      return QStringLiteral("line");
    }
    return geometry::is_circular(TopoDS::Edge(edge)) ? QStringLiteral("circle") : QStringLiteral("other");
  }
}

void setEdgeStyle(const occ::handle<AIS_Shape>& object, const Quantity_Color& color, double width,
                  Aspect_TypeOfLine type = Aspect_TOL_SOLID) {
  const occ::handle<Prs3d_Drawer>& drawer = object->Attributes();
  object->SetColor(color);
  object->SetWidth(width);
  drawer->SetWireAspect(new Prs3d_LineAspect(color, type, width));
  drawer->SetLineAspect(new Prs3d_LineAspect(color, type, width));
  drawer->SetFreeBoundaryAspect(new Prs3d_LineAspect(color, type, width));
  drawer->SetUnFreeBoundaryAspect(new Prs3d_LineAspect(color, type, width));
}

// The lines setEdgeStyle gave an object at `opacity`, blended where they
// are drawn (OCCT draws lines in its opaque pass; MaskBlend blends them
// there), with an alpha cutoff low enough to keep them.
void setLineOpacity(const occ::handle<AIS_Shape>& object, double opacity) {
  const occ::handle<Prs3d_Drawer>& drawer = object->Attributes();
  for (const occ::handle<Prs3d_LineAspect>& line :
       {drawer->WireAspect(), drawer->LineAspect(), drawer->FreeBoundaryAspect(), drawer->UnFreeBoundaryAspect()}) {
    if (line.IsNull()) {
      continue;
    }
    Quantity_ColorRGBA color = line->Aspect()->ColorRGBA();
    color.SetAlpha(static_cast<float>(opacity));
    line->Aspect()->SetInteriorColor(color);
    line->Aspect()->SetAlphaMode(Graphic3d_AlphaMode_MaskBlend, 0.01f);
  }
}

// A sketch curve's line type: dashed construction geometry, a dash-dot
// centre line, else solid; its selection highlight's too (mitcad#1619).
Aspect_TypeOfLine sketchLineType(bool construction, bool centerline) {
  return construction ? Aspect_TOL_DASH : centerline ? Aspect_TOL_DOTDASH : Aspect_TOL_SOLID;
}

// The pattern a sketch line type is laid on its curve with (mitcad#3076,
// view/SketchDashes.hpp): OCCT draws the pieces solid.
SketchDash sketchDashOf(Aspect_TypeOfLine type) {
  return type == Aspect_TOL_DASH      ? SketchDash::Dashed
         : type == Aspect_TOL_DOTDASH ? SketchDash::DashDot
                                      : SketchDash::Solid;
}

// A line type as the log names it.
QString lineTypeName(Aspect_TypeOfLine type) {
  switch (type) {
  case Aspect_TOL_DASH:
    return QStringLiteral("dashed");
  case Aspect_TOL_DOTDASH:
    return QStringLiteral("dash-dot");
  case Aspect_TOL_DOT:
    return QStringLiteral("dotted");
  default:
    return QStringLiteral("solid");
  }
}

void setPointStyle(const occ::handle<AIS_Shape>& object, const Quantity_Color& color,
                   Aspect_TypeOfMarker marker, double scale) {
  object->SetColor(color);
  object->Attributes()->SetPointAspect(new Prs3d_PointAspect(marker, color, scale));
}

// Measure's wire or guide as the view draws it (mitcad#2989): its parts
// that can be drawn and read only (view/MeasurementWire.hpp), what was
// left out logged, so that a part without usable geometry never throws out
// of the viewer.
TopoDS_Shape usableMeasurementShape(const TopoDS_Shape& shape, const QString& what) {
  int leftOut = 0;
  const TopoDS_Shape usable = usableMeasurementWire(shape, leftOut);
  if (leftOut > 0) {
    qDebug().noquote() << QStringLiteral("Preview %1: %2 parts without usable geometry left out%3")
                              .arg(what)
                              .arg(leftOut)
                              .arg(usable.IsNull() ? QStringLiteral(", nothing to draw") : QString());
  }
  return usable;
}

// A sketch point's marker or ball as an OCCT marker image (mitcad#946),
// one shared image per look and size (`key`, sketch/PointMarkers.hpp): the
// overlay paints the same over its highlights. Straight-alpha RGBA, as
// OCCT's coloured marker images are; its hover draws the image's shape in
// the hover colour.
std::map<QString, occ::handle<Graphic3d_MarkerImage>>& sketchMarkerImages() {
  static std::map<QString, occ::handle<Graphic3d_MarkerImage>> images;
  return images;
}

// The image made under `key` before; null when none was (mitcad#4966: the
// caller draws its image only then).
occ::handle<Graphic3d_MarkerImage> knownSketchMarkerImage(const QString& key) {
  const auto& images = sketchMarkerImages();
  const auto found = images.find(key);
  return found != images.end() ? found->second : occ::handle<Graphic3d_MarkerImage>();
}

occ::handle<Graphic3d_MarkerImage> sketchMarkerImage(const QString& key, const QImage& image) {
  auto& images = sketchMarkerImages();
  const auto found = images.find(key);
  if (found != images.end()) {
    return found->second;
  }
  const QImage rgba = image.convertToFormat(QImage::Format_RGBA8888);
  occ::handle<Image_PixMap> pixels = new Image_PixMap();
  if (rgba.isNull() ||
      !pixels->InitTrash(Image_Format_RGBA, static_cast<size_t>(rgba.width()), static_cast<size_t>(rgba.height()))) {
    return occ::handle<Graphic3d_MarkerImage>();
  }
  pixels->SetTopDown(true);
  for (int row = 0; row < rgba.height(); ++row) {
    std::memcpy(pixels->ChangeRow(static_cast<size_t>(row)), rgba.constScanLine(row),
                static_cast<size_t>(rgba.width()) * 4);
  }
  occ::handle<Graphic3d_MarkerImage> marker = new Graphic3d_MarkerImage(pixels);
  images.emplace(key, marker);
  return marker;
}

// A point drawn with a marker image: white as the object's colour, which
// OCCT multiplies the image's colours by.
void setPointImage(const occ::handle<AIS_Shape>& object, const occ::handle<Graphic3d_MarkerImage>& image) {
  const Quantity_Color white(Quantity_NOC_WHITE);
  object->SetColor(white);
  occ::handle<Graphic3d_AspectMarker3d> aspect = new Graphic3d_AspectMarker3d(Aspect_TOM_USERDEFINED, white, 1.0);
  aspect->SetMarkerImage(image);
  object->Attributes()->SetPointAspect(new Prs3d_PointAspect(aspect));
}

// Highlights (mitcad#149): a material that only emits its colour (no
// ambient, diffuse or specular reflection), so that light does not change
// it. A lit highlight washed out to white where the light falls on the
// face head-on, as the face itself does, and could not be told from it.
// The hover's and the overlays'; the selection's fills are lit without
// shine since mitcad#5422 (litFillMaterial).
Graphic3d_MaterialAspect flatMaterial(float transparency) {
  Graphic3d_MaterialAspect material(Graphic3d_NameOfMaterial_UserDefined);
  material.SetMaterialType(Graphic3d_MATERIAL_ASPECT); // the colour is the aspect's
  material.SetAmbientColor(Quantity_Color(Quantity_NOC_BLACK));
  material.SetDiffuseColor(Quantity_Color(Quantity_NOC_BLACK));
  material.SetSpecularColor(Quantity_Color(Quantity_NOC_BLACK));
  material.SetEmissiveColor(Quantity_Color(Quantity_NOC_WHITE));
  material.SetTransparency(transparency);
  return material;
}

// The selection's fills (mitcad#5422): lit as a body's faces are, so that a
// selected curved face keeps its light and shadow under the fill, but with
// no highlight and no emission: the aspect's colour (the selection's fill)
// reflected `reflectance` times from the directional lights and
// kAmbientReflectance times that from the ambient light (as OCCT's own
// materials, view/ViewLighting.hpp). With the reflectance
// 1 / brightestLight, at most 1 (OcctViewer::m_selectionFillReflectance; OCCT
// takes no colour over 1), no face shows more than the fill's colour itself
// (the balanced lights take the face turned most to them to 95 % of it): no
// washout to white where the light falls head-on, mitcad#149's reason for
// the flat fill (flatMaterial), which the hover keeps.
Graphic3d_MaterialAspect litFillMaterial(float transparency, double reflectance) {
  const double ambient = reflectance * kAmbientReflectance;
  Graphic3d_MaterialAspect material(Graphic3d_NameOfMaterial_UserDefined);
  material.SetMaterialType(Graphic3d_MATERIAL_ASPECT); // the colour is the aspect's
  material.SetAmbientColor(Quantity_Color(ambient, ambient, ambient, Quantity_TOC_RGB));
  material.SetDiffuseColor(Quantity_Color(reflectance, reflectance, reflectance, Quantity_TOC_RGB));
  material.SetSpecularColor(Quantity_Color(Quantity_NOC_BLACK));
  material.SetEmissiveColor(Quantity_Color(Quantity_NOC_BLACK));
  material.SetTransparency(transparency);
  return material;
}

// How much of the face under a highlight shows through it: the hover's
// and OCCT's own selection's, and the command and idle selections'
// (setHighlights; a whole body's more, as it covers more).
constexpr float kHoverTransparency = 0.5f;
constexpr float kSelectedTransparency = 0.35f;
constexpr float kWholeTransparency = 0.55f;
// A plane picked as a reference: light, so that the plane a construction
// feature makes stands out over it (mitcad#446).
constexpr float kPickedPlaneTransparency = 0.8f;
// The plane Create Sketch would take under the pointer (mitcad#3231): its
// whole square marked, more opaque than a hovered face's tint, so that it
// stands out from the plane's own pale colour and the other planes.
constexpr float kPlaneHoverTransparency = 0.35f;
// The occurrences a selected joint joins (mitcad#523): a faint tint.
constexpr float kLightTransparency = 0.82f;
// A browser row's bodies where others hide them (mitcad#1022): fainter
// than in sight, their boundaries opaque.
constexpr float kBrowserHoverThroughTransparency = 0.75f;
constexpr float kDatumPreviewTransparency = 0.2f;
// A split's extended tool (mitcad#712): the bodies and the cut show through.
constexpr float kExtendedToolTransparency = 0.6f;
// The overlaps Interference found (mitcad#5423), seen through the bodies:
// strong, about a fifth see-through; while one of them is drawn stronger
// (setPreviewEmphasis) the others are faint, and that one is opaque.
constexpr float kInterferenceTransparency = 0.2f;
constexpr float kInterferenceFaintTransparency = 0.75f;
// In the sketch points' layer (mitcad#897), a selected point's ball is
// drawn after the plain markers, which keep the default priority, so that
// it covers its point's marker at the same depth.
constexpr Graphic3d_DisplayPriority kSketchPointPriority = Graphic3d_DisplayPriority_Normal;
constexpr Graphic3d_DisplayPriority kSketchPointHighlightPriority = Graphic3d_DisplayPriority_Above;

// One of OCCT's highlight styles (the hover and OCCT's own selection) with
// the look of setHighlights(): faces see-through, in `material`: the hover's
// in a colour that light does not change (flatMaterial), the selection's lit
// without shine (litFillMaterial, mitcad#5422), so that the face's own
// shading shows through; the face's boundary, edges and vertices opaque in
// the colour, over the faces they lie on. In the top layer, which keeps the scene's
// depth, so that nearer geometry hides the highlight (OCCT draws the
// highlight of a face, edge or vertex in the topmost layer, which clears
// the depth: a face's highlight covered what lay in front of the face). A
// polygon offset brings a face's highlight just in front of the face.
// Its lines `edgeWidth` (edges, wires) and `boundaryWidth` (a face's
// boundary) device pixels wide (OcctViewer::highlightEdgeWidth, mitcad#1803).
// The faces filled in `faces` (the selection's Selected face color,
// mitcad#4295), the lines and marks in `color`.
void setHighlightStyle(const occ::handle<Prs3d_Drawer>& style, const Quantity_Color& color,
                       const Quantity_Color& faces, const Graphic3d_MaterialAspect& material, double edgeWidth,
                       double boundaryWidth) {
  // The colour of lines and marks; the faces' is the fill's below.
  // Opaque, the faces' transparency is the fill's.
  style->SetColor(color);
  style->SetTransparency(0.0f);
  style->SetDisplayMode(AIS_Shaded);
  style->SetZLayer(Graphic3d_ZLayerId_Top);
  occ::handle<Graphic3d_AspectFillArea3d> fill = new Graphic3d_AspectFillArea3d();
  fill->SetInteriorStyle(Aspect_IS_SOLID);
  fill->SetInteriorColor(faces);
  fill->SetFrontMaterial(material);
  fill->SetBackMaterial(material);
  fill->SetDistinguishOff();
  style->SetBasicFillAreaAspect(fill);
  // The aspects a face's, edge's or vertex's own highlight is drawn with
  // (the colour above replaces theirs).
  style->SetupOwnShadingAspect();
  style->ShadingAspect()->Aspect()->SetPolygonOffsets(Aspect_POM_Fill, 0.0f, -2.0f);
  style->SetFaceBoundaryDraw(true);
  style->SetFaceBoundaryAspect(new Prs3d_LineAspect(color, Aspect_TOL_SOLID, boundaryWidth));
  style->WireAspect()->SetWidth(edgeWidth);
  style->LineAspect()->SetWidth(edgeWidth);
  style->FreeBoundaryAspect()->SetWidth(edgeWidth);
  style->UnFreeBoundaryAspect()->SetWidth(edgeWidth);
}

// As above, the faces in the lines' colour, flat (the hover's styles: told
// apart from the selection's lit fill, mitcad#5422).
void setHighlightStyle(const occ::handle<Prs3d_Drawer>& style, const Quantity_Color& color,
                       float transparency, double edgeWidth, double boundaryWidth) {
  setHighlightStyle(style, color, color, flatMaterial(transparency), edgeWidth, boundaryWidth);
}

// The colour of a body's edges where they are drawn alone (wireframe): its
// appearance's colour, darker, or the plain edges' colour (Preferences ›
// Display › Body edge color, mitcad#3839; the Edge role by default).
Quantity_Color wireColor(const QColor& color, const Quantity_Color& plain = kEdgeColor) {
  return color.isValid() ? occtColor(color.darker(170)) : plain;
}

// How a body's plain edges are drawn (OcctViewer::plainEdgeColor and
// plainEdgeWidth, mitcad#3839): Preferences › Display › Body edge color
// and Body edge width, or the default look under an edited sketch. `wire`
// is the colour of its edges where the wireframe styles draw them alone
// (OcctViewer::wireEdgeColor, mitcad#5819): resolved once, for Wireframe's
// lines, the paper styles' outlines of curved faces and their edges in
// sight alike.
struct PlainEdges {
  Quantity_Color color = kEdgeColor;
  double width = kPlainEdgeWidth;
  Quantity_Color wire = kEdgeColor;
};

// Whether the bodies are drawn with their faces' colours. Translucent
// (mitcad#3256) draws them shaded too, as ghosts (showBody), so that a
// transparent or faded body is see-through there as in the other shaded
// styles.
bool shadedFaces(VisualStyle visual) {
  return visual == VisualStyle::Shaded || visual == VisualStyle::ShadedVisibleEdges ||
         visual == VisualStyle::ShadedHiddenEdges || visual == VisualStyle::Translucent ||
         visual == VisualStyle::ShadedHiddenEdgesOnHover; // drawn as Shaded (mitcad#5160)
}

// What the shaded view draws of a look's texture (mitcad#2186): its image
// file, repeat, rotation and projection; empty without one it draws (none,
// its image not found, or laid by a mesh's own texture coordinates).
QString viewTextureKey(const Appearance& a) {
  if (!a.hasTexture || a.texture.uv || a.texture.file.isEmpty()) {
    return QString();
  }
  return QStringLiteral("%1|%2|%3|%4|%5|%6")
      .arg(a.texture.file)
      .arg(a.texture.width)
      .arg(a.texture.height)
      .arg(a.texture.rotation)
      .arg(a.texture.grain ? 2 : a.texture.planar ? 1 : 0)
      .arg(a.texture.tint.name(QColor::HexRgb));
}

// The same faces in the same colours and textures.
bool sameFaceColors(const std::vector<BodyDisplay::FaceLook>& a, const std::vector<BodyDisplay::FaceLook>& b) {
  return std::equal(a.begin(), a.end(), b.begin(), b.end(),
                    [](const BodyDisplay::FaceLook& x, const BodyDisplay::FaceLook& y) {
                      return x.faces == y.faces && x.color == y.color &&
                             viewTextureKey(x.appearance) == viewTextureKey(y.appearance);
                    });
}

// A look in the shaded view (mitcad#2186): its colour (the default body
// colour when invalid), and the texture of its base colour image when the
// appearance has one the view draws (viewTextureKey).
ViewLook viewLookOf(const Appearance* appearance, const QColor& color) {
  ViewLook look;
  look.color = color.isValid() ? occtColor(color) : kBodyColor;
  if (appearance == nullptr || viewTextureKey(*appearance).isEmpty()) {
    return look;
  }
  const AppearanceTexture& texture = appearance->texture;
  look.texture = viewTexture(texture.file);
  look.width = texture.width > 0.0 ? texture.width : 100.0;
  look.height = texture.height > 0.0 ? texture.height : 100.0;
  look.rotation = texture.rotation;
  look.projection = texture.grain    ? ViewProjection::Grain
                    : texture.planar ? ViewProjection::Planar
                                     : ViewProjection::Box;
  // The image times the texture's tint (mitcad#3712).
  look.tint = occtColor(texture.tint.isValid() ? texture.tint : QColor(Qt::white));
  return look;
}

// A body with textures in the shaded styles (mitcad#2186): its own look
// and its face groups', when one of them is textured; null otherwise.
// `grainOffset` is the placed body's offset into the images laid along the
// grain (mitcad#2605). A mesh body's faces are drawn from its display copy
// `meshShading` (mitcad#2852).
occ::handle<TexturedBody> texturedBodyOf(const geometry::Shape& named, const Appearance* appearance,
                                         const QColor& color, const std::vector<BodyDisplay::FaceLook>& faceLooks,
                                         VisualStyle visual, const std::shared_ptr<const ViewEdges>& edges,
                                         const std::shared_ptr<const MeshShading>& meshShading,
                                         const std::array<double, 2>& grainOffset,
                                         const render::GrainDirection& grainAlong) {
  if (!shadedFaces(visual)) {
    return occ::handle<TexturedBody>();
  }
  std::vector<ViewLook> looks{viewLookOf(appearance, color)};
  std::unordered_map<const TopoDS_TShape*, std::size_t> faceLook;
  for (const BodyDisplay::FaceLook& group : faceLooks) {
    looks.push_back(viewLookOf(&group.appearance, group.color));
    for (const int face : group.faces) {
      if (face >= 0 && face < named.face_count()) {
        faceLook[named.face(face).TShape().get()] = looks.size() - 1;
      }
    }
  }
  if (std::none_of(looks.begin(), looks.end(), [](const ViewLook& look) { return !look.texture.IsNull(); })) {
    return occ::handle<TexturedBody>();
  }
  return new TexturedBody(std::move(looks), std::move(faceLook), edges, named.occt(), grainOffset, meshShading,
                          grainAlong);
}

// The same faces with the same look in the rendered view.
bool sameFaceLooks(const std::vector<BodyDisplay::FaceLook>& a, const std::vector<BodyDisplay::FaceLook>& b) {
  return std::equal(a.begin(), a.end(), b.begin(), b.end(),
                    [](const BodyDisplay::FaceLook& x, const BodyDisplay::FaceLook& y) {
                      return x.faces == y.faces && x.appearance.sameLook(y.appearance);
                    });
}

// The bodies' highlight in the modeling view (mitcad#4846,
// view/ViewLighting.hpp): OCCT's default shading material (Brass) adds a
// warm highlight of 99 % of white, which washed a flat face near the Main
// light's half-way vector out to white as a whole; the bodies take a
// neutral one of a quarter of white (kBodySpecular) at the same shininess
// (kBodyShininess). Set on the body's own shading aspect after its color
// (AIS_Shape::SetColor changes only the material's ambient and diffuse
// colors, so later color changes keep it) and before the faces' own colors,
// whose aspects copy the body's, as a textured body's face groups do.
void setBodyHighlight(const occ::handle<AIS_Shape>& body) {
  const occ::handle<Prs3d_Drawer>& drawer = body->Attributes();
  if (!drawer->HasOwnShadingAspect()) {
    drawer->SetupOwnShadingAspect();
  }
  const occ::handle<Graphic3d_AspectFillArea3d>& faces = drawer->ShadingAspect()->Aspect();
  const Quantity_Color specular(kBodySpecular[0], kBodySpecular[1], kBodySpecular[2], Quantity_TOC_RGB);
  const float shininess = static_cast<float>(kBodyShininess / 128.0);
  faces->ChangeFrontMaterial().SetSpecularColor(specular);
  faces->ChangeFrontMaterial().SetShininess(shininess);
  faces->ChangeBackMaterial().SetSpecularColor(specular);
  faces->ChangeBackMaterial().SetShininess(shininess);
}

// A body a section's plane cuts (Section Analysis, Hide Above Sketch): its
// faces behind the caps drawn on its cut faces, which lie behind the plane
// (mitcad#784, kSectionOffsetFactor). OCCT's own offset leaves a body's
// faces too near the plane: the caps had to come in front of the plane to
// cover them, and hid a sketch's curves and points on it.
void behindSection(const occ::handle<AIS_Shape>& body, bool sectioned) {
  if (!sectioned) {
    return;
  }
  const occ::handle<Prs3d_Drawer>& drawer = body->Attributes();
  if (!drawer->HasOwnShadingAspect()) {
    drawer->SetupOwnShadingAspect();
  }
  drawer->ShadingAspect()->Aspect()->SetPolygonOffsets(Aspect_POM_Fill, kSectionOffsetFactor,
                                                       kSectionedBodyOffsetUnits);
}

// Whether a shape is closed solids only: every face in a solid's shell and
// every shell closed (its flag, or its edges each shared by two of its
// faces). The inside of such a shape is never seen but through its front
// faces.
bool closedSolidsOnly(const TopoDS_Shape& shape) {
  if (shape.IsNull() || TopExp_Explorer(shape, TopAbs_FACE, TopAbs_SOLID).More()) {
    return false;
  }
  bool any = false;
  for (TopExp_Explorer solid(shape, TopAbs_SOLID); solid.More(); solid.Next()) {
    if (TopExp_Explorer(solid.Current(), TopAbs_FACE, TopAbs_SHELL).More()) {
      return false;
    }
    for (TopExp_Explorer shell(solid.Current(), TopAbs_SHELL); shell.More(); shell.Next()) {
      if (!shell.Current().Closed() && !BRep_Tool::IsClosed(shell.Current())) {
        return false;
      }
      any = true;
    }
  }
  return any;
}

// A see-through body or preview drawn double-sided showed a pattern of
// triangles on a sphere and other doubly curved faces at some view angles
// (mitcad#1575, GitHub #219): OCCT blends transparent triangles in their
// order in the mesh and writes their depth, so where a near triangle was
// drawn first the far side's triangle behind it failed the depth test,
// and where it was drawn later it was blended in. A closed solid's back
// faces are only ever seen through its front faces: they are left out
// (culled), so that one layer is blended wherever the body is, in any
// order. Open shapes (surfaces, a section's cut body) stay double-sided, as
// their back faces are seen. OCCT's own culling of closed shapes (the
// aspect's Auto) is off for transparent ones; the culling asked for here
// is not. Order-independent transparency (Graphic3d_RTM_BLEND_OIT) was not
// chosen: it changes how every transparent object of the view blends.
// Whether the back faces are culled.
bool cullHiddenBackFaces(const occ::handle<AIS_Shape>& object) {
  if (!closedSolidsOnly(object->Shape())) {
    return false;
  }
  const occ::handle<Prs3d_Drawer>& drawer = object->Attributes();
  if (!drawer->HasOwnShadingAspect()) {
    drawer->SetupOwnShadingAspect();
  }
  drawer->ShadingAspect()->Aspect()->SetFaceCulling(Graphic3d_TypeOfBackfacingModel_BackCulled);
  return true;
}

// For UI tests (mitcad#1575): a see-through look as the log names it.
QString seeThroughLook(const occ::handle<AIS_Shape>& object, bool culled) {
  return QStringLiteral("transparency %1, %2")
      .arg(object->Transparency())
      .arg(culled ? QStringLiteral("back faces culled") : QStringLiteral("both sides drawn"));
}

occ::handle<AIS_Shape> makeBodyObject(const geometry::Shape& named, BodyDisplay::Style style, const QColor& color,
                                      const Appearance* appearance,
                                      const std::vector<BodyDisplay::FaceLook>& faceLooks, VisualStyle visual,
                                      const QColor& paper, bool sectioned,
                                      const std::shared_ptr<const ViewEdges>& edges,
                                      const std::shared_ptr<const MeshShading>& meshShading,
                                      const std::array<double, 2>& grainOffset,
                                      const render::GrainDirection& grainAlong, const PlainEdges& plain) {
  const TopoDS_Shape& shape = named.occt();
  // A cone's tip and every other apex shaded as the surface is up to it
  // (mitcad#5624): each apex node of the view's meshes, one per triangle
  // there, with the surface's normal beside the apex at its place round it
  // (io/apex_mesh.hpp), before OCCT's presentation computes the others.
  io::set_apex_normals(shape);
  // Its lines from the copies of its edges where it has them (mitcad#1633);
  // a mesh body shaded with its sharp edges kept (mitcad#2795).
  const auto object = [&shape, &edges, &meshShading]() -> occ::handle<AIS_Shape> {
    if (edges) {
      return new FineEdges<AIS_Shape>(edges, shape);
    }
    if (meshShading) {
      return new ShadedMeshBody(meshShading, shape);
    }
    return new AIS_Shape(shape);
  };
  if (style == BodyDisplay::Style::New) {
    occ::handle<AIS_Shape> body = object();
    body->SetColor(kPreviewColor);
    behindSection(body, sectioned);
    body->SetTransparency(0.5);
    return body;
  }
  if (style == BodyDisplay::Style::Tool || style == BodyDisplay::Style::CutTool) {
    // As the command's tool preview (setPreview), but pickable (mitcad#561).
    occ::handle<AIS_Shape> body = object();
    body->SetColor(style == BodyDisplay::Style::CutTool ? kCutToolColor : kPreviewColor);
    behindSection(body, sectioned);
    body->SetTransparency(0.5);
    return body;
  }
  if (style == BodyDisplay::Style::Ghost) {
    // Faint enough to see and pick what lies behind (mitcad#147).
    occ::handle<AIS_Shape> body = object();
    body->SetColor(color.isValid() ? occtColor(color) : kBodyColor);
    setBodyHighlight(body);
    behindSection(body, sectioned);
    body->SetTransparency(kGhostTransparency);
    return body;
  }
  // Faces with appearances of their own (mitcad#53) in their colours, in
  // the shaded styles.
  // Textures (mitcad#2186): a body or face with a texture the view draws
  // takes the textured presentation, which draws the face groups' colours
  // too.
  const occ::handle<TexturedBody> textured =
      texturedBodyOf(named, appearance, color, faceLooks, visual, edges, meshShading, grainOffset, grainAlong);
  const bool faceColors = !faceLooks.empty() && shadedFaces(visual) && textured.IsNull();
  occ::handle<AIS_ColoredShape> colored;
  if (faceColors) {
    // A mesh body's shaded from its display copy, the faces' colors on
    // their copies (mitcad#2852).
    colored = edges         ? new FineEdges<AIS_ColoredShape>(edges, shape)
              : meshShading ? occ::handle<AIS_ColoredShape>(new ColoredMeshBody(meshShading, shape))
                            : new AIS_ColoredShape(shape);
  }
  occ::handle<AIS_Shape> body = !textured.IsNull() ? occ::handle<AIS_Shape>(textured)
                                : faceColors        ? occ::handle<AIS_Shape>(colored)
                                                    : object();
  body->SetColor(color.isValid() ? occtColor(color) : kBodyColor);
  // Before the faces' own colours: their aspects copy the body's.
  setBodyHighlight(body);
  behindSection(body, sectioned);
  if (faceColors) {
    for (const BodyDisplay::FaceLook& look : faceLooks) {
      for (const int face : look.faces) {
        if (face >= 0 && face < named.face_count()) {
          colored->SetCustomColor(named.face(face), look.color.isValid() ? occtColor(look.color) : kBodyColor);
        }
      }
    }
  }
  const occ::handle<Prs3d_Drawer>& drawer = body->Attributes();
  switch (visual) {
  case VisualStyle::ShadedVisibleEdges:
    // Its dark edges are an object of their own in the visible edges'
    // layer (drawBody), as in the hidden-edge styles: drawn against the
    // other bodies' faces without the faces' offset (mitcad#5232).
    break;
  case VisualStyle::Wireframe: {
    const Quantity_Color wire = plain.wire;
    setEdgeStyle(body, wire, plain.width);
    // Edges only, no lines across the faces.
    drawer->SetUIsoAspect(new Prs3d_IsoAspect(wire, Aspect_TOL_SOLID, 1.0, 0));
    drawer->SetVIsoAspect(new Prs3d_IsoAspect(wire, Aspect_TOL_SOLID, 1.0, 0));
    break;
  }
  case VisualStyle::WireframeHiddenEdges:
  case VisualStyle::WireframeVisibleEdges: {
    // The faces in the background's colour, unlit, as paper: they hide the
    // edges behind them, which Wireframe with Hidden Edges then draws
    // dashed and Wireframe with Visible Edges Only leaves out (mitcad#2155).
    // (OCCT draws see-through faces after every layer that shares the
    // depth buffer, so invisible faces cannot hide edges.)
    body->SetColor(occtColor(paper));
    const occ::handle<Graphic3d_AspectFillArea3d>& faces = drawer->ShadingAspect()->Aspect();
    faces->SetShadingModel(Graphic3d_TypeOfShadingModel_Unlit);
    // The outlines of curved faces (a cylinder's sides seen from the side)
    // in the edges' colour and width: OCCT's outline draws the back faces
    // again, pushed out along their normals by the width, where the front
    // faces do not cover them. It draws only where back faces are culled:
    // the closed shells of an opaque solid, not an open surface body's
    // faces nor a body a section's planes clip.
    faces->SetDrawSilhouette(true);
    faces->SetEdgeColor(plain.wire);
    faces->SetEdgeWidth(plain.width);
    break;
  }
  case VisualStyle::Shaded:
  case VisualStyle::ShadedHiddenEdges:
  case VisualStyle::Translucent: // its normal bodies are ghosts (showBody)
  // As Shaded; the hovered body's edges are the hover's (mitcad#5160).
  case VisualStyle::ShadedHiddenEdgesOnHover:
    break; // the hidden-edge style adds its edges separately
  }
  return body;
}

// A body's presentation. One with faces OCCT's mesher failed on when the
// job meshed it for display is never meshed here, on the UI thread
// (viewMeshes, mitcad#589): its presentation and selection draw the faces
// that have a triangulation. Nor is one a job meshed to the end (or an
// open gave its stored meshes, drawerMeshes, mitcad#878): its drawers would
// run the mesher over it again, only to keep every face.
// Whether a face of the shape has a triangulation (a job meshed it).
bool hasAnyTriangulation(const TopoDS_Shape& shape) {
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    TopLoc_Location location;
    if (!BRep_Tool::Triangulation(TopoDS::Face(it.Current()), location).IsNull()) {
      return true;
    }
  }
  return false;
}

// Draws a shape of the model's (a body's faces and edges, a highlight, the
// hidden edges) without meshing it here (mitcad#1553). The model's worker
// and the background evaluation read the same faces and edges on their own
// threads (an input copy walks each edge's curve records), and a
// presentation that meshed one here added a 3D polygon to an edge's records
// meanwhile (an edge highlight at the view's deviation): that damaged the
// heap, and a join crashed later where memory was freed. Faces a job
// meshed (each face triangulated, each edge with its polygon on it) are
// drawn from those meshes; only a shape with a face left without a
// triangulation (a body no job meshed, and the view's own sketch profiles
// and datum planes, which no model thread reads: setProfiles, setDatums,
// mitcad#1586) is still meshed by its presentation, as before. The lines
// (edges, face boundaries) of bodies, highlights and the hover are drawn
// from detached copies of the edges, cut finely (fineShape, FineEdges,
// view/ViewEdges.hpp, mitcad#1633): never from the faces' meshes, whose
// deviation grows with the body's size, and never by meshing an edge of
// the model's. Nor is a highlight of faces a job left without a
// triangulation when it meshed their body for display (`mayMesh` false,
// OcctViewer::unmeshableFaces, mitcad#4562): faces OCCT's mesher fails on,
// left unfilled as their body leaves them.
void drawWithoutMeshing(const occ::handle<AIS_Shape>& object, bool mayMesh = true) {
  limitPresentationMeshing(object->Shape(), object->Attributes(), mayMesh);
}

occ::handle<AIS_Shape> makeBody(const geometry::Shape& named, BodyDisplay::Style style, const QColor& color,
                                const Appearance* appearance,
                                const std::vector<BodyDisplay::FaceLook>& faceLooks, VisualStyle visual,
                                const QColor& paper, bool sectioned,
                                const std::shared_ptr<const ViewEdges>& edges,
                                const std::shared_ptr<const MeshShading>& meshShading,
                                const std::array<double, 2>& grainOffset,
                                const render::GrainDirection& grainAlong, const PlainEdges& plain) {
  occ::handle<AIS_Shape> body = makeBodyObject(named, style, color, appearance, faceLooks, visual, paper, sectioned,
                                               edges, meshShading, grainOffset, grainAlong, plain);
  if (!drawerMeshes(named)) {
    body->Attributes()->SetAutoTriangulation(false);
  }
  return body;
}

// How far a point is from a line of pixels (one point: from it).
double distanceToLine(const QPointF& position, const QPolygonF& line) {
  if (line.isEmpty()) {
    return std::numeric_limits<double>::infinity();
  }
  QPointF d = line.front() - position;
  double nearest = std::hypot(d.x(), d.y());
  for (int i = 0; i + 1 < line.size(); ++i) {
    const QPointF a = line[i];
    const QPointF ab = line[i + 1] - a;
    const double length2 = QPointF::dotProduct(ab, ab);
    const double t = length2 > 1e-12 ? std::clamp(QPointF::dotProduct(position - a, ab) / length2, 0.0, 1.0) : 0.0;
    d = a + ab * t - position;
    nearest = std::min(nearest, std::hypot(d.x(), d.y()));
  }
  return nearest;
}

} // namespace

QString faceLookLog(const std::string& uid, const BodyDisplay::FaceLook& look) {
  QString text = QStringLiteral("%1 %2 %3")
                     .arg(QString::fromStdString(uid), look.appearance.id)
                     .arg(static_cast<qulonglong>(look.faces.size()));
  if (!viewTextureKey(look.appearance).isEmpty()) {
    text += QStringLiteral(" textured");
  }
  return text;
}

#ifdef MITCAD_OCCT_EGL
// Qt on X11 with GLX (mitcad#2292): the view's own EGL context, the
// framebuffer OCCT draws the view into there (wrapped as Qt's is), and the
// last frame read back from it, which paintGL() paints into Qt's.
struct OcctViewer::ViewEgl {
  std::unique_ptr<ViewEglContext> context;
  occ::handle<OpenGl_FrameBuffer> framebuffer;
  // The last frame's pixels as glReadPixels gives them (rows from the
  // bottom, 4 bytes a pixel), read in the view's own context; `pending`
  // until copied into `frame` with Qt's context current (takeViewEglFrame).
  std::vector<uchar> pixels;
  QSize pixelsSize;
  bool pending = false;
  // The image paintGL() paints into Qt's framebuffer. Qt's paint engine
  // keeps a texture of it, which goes when the image changes or ends: that
  // happens only while Qt's context is current (mitcad#3343).
  QImage frame;
  // Why the context was not made: made once, not at every frame.
  QString failure;
};
#endif

OcctViewer::ViewGlCurrent::ViewGlCurrent(OcctViewer& viewer) {
#ifdef MITCAD_OCCT_EGL
  ViewEgl* own = viewer.m_viewEgl.get();
  if (own == nullptr || own->context == nullptr || own->context->isCurrent()) {
    return;
  }
  m_qtContext = QOpenGLContext::currentContext();
  if (m_qtContext != nullptr) {
    m_qtSurface = m_qtContext->surface();
    GLint bound = 0;
    m_qtContext->functions()->glGetIntegerv(GL_FRAMEBUFFER_BINDING, &bound);
    m_qtFramebuffer = bound;
    m_qtContext->doneCurrent();
  }
  if (!own->context->makeCurrent()) {
    m_ok = false;
    if (m_qtContext != nullptr && m_qtSurface != nullptr && m_qtContext->makeCurrent(m_qtSurface)) {
      m_qtContext->functions()->glBindFramebuffer(GL_FRAMEBUFFER, static_cast<GLuint>(m_qtFramebuffer));
    }
    return;
  }
  m_viewer = &viewer;
  m_frameKey = own->frame.cacheKey();
#else
  // OCCT draws with Qt's context: nothing to switch (AppleClang's
  // -Wunused-private-field reads these as used).
  (void)viewer;
  (void)m_viewer;
  (void)m_qtContext;
  (void)m_qtSurface;
  (void)m_qtFramebuffer;
  (void)m_frameKey;
#endif
}

OcctViewer::ViewGlCurrent::~ViewGlCurrent() {
#ifdef MITCAD_OCCT_EGL
  if (m_viewer == nullptr) {
    return;
  }
  // The image Qt paints the frame from changed or ended while Qt's context
  // was not current (mitcad#3343): Qt kept the deletion of its texture for
  // the makeCurrent() below, the first call into Qt's GLX driver after the
  // view's EGL one, where a 0.79 session ended (SIGABRT in the driver).
  // Nothing here changes it any more; said in the log if something does,
  // which the GLX runs of tools/ui-view-resize-test.sh check.
  static bool told = false;
  if (!told && m_viewer->m_viewEgl->frame.cacheKey() != m_frameKey) {
    told = true;
    qWarning().noquote() << QStringLiteral(
        "3D view: the frame painted into the window changed while the view's own EGL context was current");
  }
  m_viewer->m_viewEgl->context->doneCurrent();
  if (m_qtContext != nullptr && m_qtSurface != nullptr && m_qtContext->makeCurrent(m_qtSurface)) {
    m_qtContext->functions()->glBindFramebuffer(GL_FRAMEBUFFER, static_cast<GLuint>(m_qtFramebuffer));
  }
#endif
}

// The rendered view's image as a rectangle over the whole view (2D
// persistence, in device pixels from the lower left corner), unlit and
// textured with the image.
// Installed only for timing runs, before the quad's first primitive. OCCT
// creates and uploads the texture lazily in ApplyAspects(), on this context.
class RenderedUploadTiming final : public OpenGl_Element {
public:
  explicit RenderedUploadTiming(QString detail) : m_detail(std::move(detail)) {}

  void Render(const occ::handle<OpenGl_Workspace>& workspace) const override {
    if (m_measured) {
      return;
    }
    m_measured = true;
    static const bool synchronize = qEnvironmentVariableIntValue("MITCAD_RENDER_TEST_SYNC_UPLOAD") == 1;
    const auto& gl = workspace->GetGlContext();
    if (synchronize) {
      ScopedTiming drain("render upload prior drain");
      drain.setDetail(m_detail);
      gl->core11fwd->glFinish();
    }
    ScopedTiming upload("render upload submit");
    workspace->ApplyAspects();
    upload.setDetail(m_detail);
    upload.finish();
    if (synchronize) {
      ScopedTiming wait("render upload completion wait");
      wait.setDetail(m_detail);
      gl->core11fwd->glFinish();
    }
  }

  void Release(OpenGl_Context*) override {}
  bool IsFillDrawMode() const override { return true; }

private:
  QString m_detail;
  mutable bool m_measured = false;
};

#ifdef __APPLE__
class RenderedSurfaceElement final : public OpenGl_Element {
public:
  explicit RenderedSurfaceElement(std::shared_ptr<render::MacFrameDisplay> display) : m_display(std::move(display)) {}
  void Render(const occ::handle<OpenGl_Workspace>&) const override { m_display->draw(); }
  void Release(OpenGl_Context* context) override { m_display->release(context); }
  bool IsFillDrawMode() const override { return true; }
private:
  std::shared_ptr<render::MacFrameDisplay> m_display;
};
#endif

class OcctViewer::RenderedImageQuad : public AIS_InteractiveObject {
public:
  RenderedImageQuad() {
    SetTransformPersistence(new Graphic3d_TransformPers(Graphic3d_TMF_2d, Aspect_TOTP_LEFT_LOWER));
    SetInfiniteState(true);
  }

  // True when the size changed (the rectangle must be computed again).
  bool setImage(const occ::handle<Graphic3d_Texture2D>& texture, int width, int height,
                const QString& timingDetail) {
    bool resized = width != m_width || height != m_height || texture != m_texture;
#ifdef __APPLE__
    resized = resized || static_cast<bool>(m_surface);
    m_surface.reset();
#endif
    m_texture = texture;
    m_width = width;
    m_height = height;
    m_timingDetail = timingDetail;
    return resized;
  }

#ifdef __APPLE__
  bool setSurface(const std::shared_ptr<render::MacFrameDisplay>& display) {
    const bool changed = m_surface != display;
    m_surface = display;
    m_texture.Nullify();
    return changed;
  }
#endif

  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>&, const occ::handle<Prs3d_Presentation>& presentation,
               const int) override {
#ifdef __APPLE__
    if (m_surface) {
      occ::handle<Graphic3d_AspectFillArea3d> aspect = new Graphic3d_AspectFillArea3d();
      aspect->SetShadingModel(Graphic3d_TypeOfShadingModel_Unlit);
      const auto group = presentation->NewGroup();
      group->SetGroupPrimitivesAspect(aspect);
      // A custom GL element has no OCCT primitive array to establish bounds.
      // Keep its infinite 2D presentation nonempty and out of model fitting.
      group->SetMinMaxValues(0, 0, 0, 1, 1, 0);
      const auto glGroup = occ::handle<OpenGl_Group>::DownCast(group);
      if (!glGroup.IsNull()) glGroup->AddElement(new RenderedSurfaceElement(m_surface));
      return;
    }
#endif
    if (m_texture.IsNull() || m_width <= 0 || m_height <= 0) {
      return;
    }
    const auto w = static_cast<double>(m_width);
    const auto h = static_cast<double>(m_height);
    occ::handle<Graphic3d_ArrayOfTriangles> quad = new Graphic3d_ArrayOfTriangles(4, 6, Graphic3d_ArrayFlags_VertexTexel);
    quad->AddVertex(gp_Pnt(0, 0, 0), gp_Pnt2d(0, 0));
    quad->AddVertex(gp_Pnt(w, 0, 0), gp_Pnt2d(1, 0));
    quad->AddVertex(gp_Pnt(w, h, 0), gp_Pnt2d(1, 1));
    quad->AddVertex(gp_Pnt(0, h, 0), gp_Pnt2d(0, 1));
    quad->AddEdges(1, 2, 3);
    quad->AddEdges(1, 3, 4);
    occ::handle<Graphic3d_AspectFillArea3d> aspect = new Graphic3d_AspectFillArea3d();
    aspect->SetInteriorStyle(Aspect_IS_SOLID);
    aspect->SetShadingModel(Graphic3d_TypeOfShadingModel_Unlit);
    aspect->SetInteriorColor(Quantity_Color(Quantity_NOC_WHITE));
    aspect->SetFaceCulling(Graphic3d_TypeOfBackfacingModel_DoubleSided);
    aspect->SetTextureMap(m_texture);
    aspect->SetTextureMapOn();
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(aspect);
    if (timingLogged()) {
      const auto glGroup = occ::handle<OpenGl_Group>::DownCast(group);
      if (!glGroup.IsNull()) {
        glGroup->AddElement(new RenderedUploadTiming(m_timingDetail));
      }
    }
    group->AddPrimitiveArray(quad);
  }
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}

private:
#ifdef __APPLE__
  std::shared_ptr<render::MacFrameDisplay> m_surface;
#endif
  occ::handle<Graphic3d_Texture2D> m_texture;
  int m_width = 0;
  int m_height = 0;
  QString m_timingDetail;
};

namespace {

bool drawsHiddenEdges(VisualStyle style) {
  return style == VisualStyle::ShadedHiddenEdges || style == VisualStyle::WireframeHiddenEdges;
}

// Whether a body's edges in sight are drawn in their own layer, against
// the faces' depth: in the hidden-edge styles, in Wireframe with Visible
// Edges Only, which has their faces without the dashed edges behind them
// (mitcad#2155), and in Shaded with Visible Edges Only, whose edges were
// its faces' boundaries until the other bodies' faces had to hide them
// without the faces' offset (mitcad#5232, view/BodyStencil.hpp).
bool drawsEdgeLayers(VisualStyle style) {
  return drawsHiddenEdges(style) || style == VisualStyle::WireframeVisibleEdges ||
         style == VisualStyle::ShadedVisibleEdges;
}

// The paper styles: the faces in the background's middle colour, unlit,
// hiding the edges behind them.
bool paperFaces(VisualStyle style) {
  return style == VisualStyle::WireframeHiddenEdges || style == VisualStyle::WireframeVisibleEdges;
}

// The edges of a shape, each once.
TopoDS_Shape edgesOf(const TopoDS_Shape& shape) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  TopoDS_Compound compound;
  BRep_Builder builder;
  builder.MakeCompound(compound);
  for (int i = 1; i <= edges.Extent(); ++i) {
    builder.Add(compound, edges(i));
  }
  return compound;
}

// Rounds a camera vector for the log ("-0" as "0").
QString vectorText(const gp_XYZ& v) {
  QStringList parts;
  for (const double c : {v.X(), v.Y(), v.Z()}) {
    QString text = QString::number(std::round(c * 1000.0) / 1000.0, 'f', 3);
    while (text.endsWith(QLatin1Char('0'))) {
      text.chop(1);
    }
    if (text.endsWith(QLatin1Char('.'))) {
      text.chop(1);
    }
    parts << (text == QStringLiteral("-0") ? QStringLiteral("0") : text);
  }
  return parts.join(QLatin1Char(' '));
}

// The side of the view cube the eye is on when the view looks along
// `along` (mitcad#1060, for UI tests): FRONT when it looks along +Y (the
// eye on the -Y side), BACK, LEFT, RIGHT, TOP or BOTTOM likewise, and an
// oblique side when the direction is along no axis.
QString cubeSideSeenFrom(const gp_Dir& along) {
  const double axisLimit = 1.0 - 1e-6;
  if (along.Y() >= axisLimit) {
    return QStringLiteral("FRONT");
  }
  if (along.Y() <= -axisLimit) {
    return QStringLiteral("BACK");
  }
  if (along.X() >= axisLimit) {
    return QStringLiteral("LEFT");
  }
  if (along.X() <= -axisLimit) {
    return QStringLiteral("RIGHT");
  }
  if (along.Z() <= -axisLimit) {
    return QStringLiteral("TOP");
  }
  if (along.Z() >= axisLimit) {
    return QStringLiteral("BOTTOM");
  }
  return QStringLiteral("an oblique side");
}

// A cube face, edge or corner by the directions it looks from ("front",
// "front-top", "front-right-top"), for the log.
QString cubeName(V3d_TypeOfOrientation orientation) {
  const gp_Dir d = V3d::GetProjAxis(orientation);
  QStringList parts;
  if (d.Y() < -1e-6) {
    parts << QStringLiteral("front");
  } else if (d.Y() > 1e-6) {
    parts << QStringLiteral("back");
  }
  if (d.X() > 1e-6) {
    parts << QStringLiteral("right");
  } else if (d.X() < -1e-6) {
    parts << QStringLiteral("left");
  }
  if (d.Z() > 1e-6) {
    parts << QStringLiteral("top");
  } else if (d.Z() < -1e-6) {
    parts << QStringLiteral("bottom");
  }
  return parts.join(QLatin1Char('-'));
}

// A sketch profile's presentation. Its face has no triangulation, and the
// presentation meshes it here, on the UI thread, with auto-triangulation on
// (its faces and their edges): that is safe because the face is the view's
// own, not shared with a model thread (mitcad#1586, see setProfiles). Its
// outline is drawn from copies of its edges cut as the sketch's curves are
// (mitcad#1633, view/ViewEdges.hpp), so that it lies on them: the face's
// own mesh is cut by the profile's size. Filled in `look`'s colour at its
// transparency (Preferences › Sketch › Profile fill, mitcad#4496; the
// ProfileFill role at 0.6 by default).
//
// How near a shown sketch curve a region's edge lies all along for the
// curve to draw its stroke instead of the region's outline (mitcad#5779):
// twice the view lines' chordal error. The region's edges and the curves
// are made from the same numbers, so they lie on each other to rounding;
// an edge farther off keeps its outline.
constexpr double kOutlineCoverTolerance = 2.0 * kViewEdgeDeviation;
// The places along a region's edge that must each lie on a shown curve, as
// fractions of its range: its ends and between them.
constexpr std::array<double, 6> kOutlineCoverSamples{0.01, 0.2, 0.4, 0.6, 0.8, 0.99};

// The shown curves of one sketch, found by place (mitcad#5779): a grid of
// cells over their boxes, so that a point asks only the curves whose box
// (widened by the tolerance) it lies in. Filled and finished on the
// window's thread (the curves measured on all cores, mitcad#5495), then
// only read, from any thread.
class CurveCover {
public:
  explicit CurveCover(double tolerance = kOutlineCoverTolerance) : m_tolerance(tolerance) {}

  // The edges of a shown curve's shape (placed as it is drawn).
  void add(const TopoDS_Shape& curve) {
    for (TopExp_Explorer edges(curve, TopAbs_EDGE); edges.More(); edges.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(edges.Current());
      if (!BRep_Tool::Degenerated(edge)) {
        Curve added;
        added.edge = edge;
        m_curves.push_back(std::move(added));
      }
    }
  }

  // The curves added measured, and the grid made from them.
  void finish() {
    m_cells.clear();
    m_wide.clear();
    m_all.SetVoid();
    // Each task reads its own curve's edge and writes that curve only.
    OSD_Parallel::For(
        0, static_cast<int>(m_curves.size()),
        [this](int i) { measure(m_curves[static_cast<std::size_t>(i)]); }, m_curves.size() < 64);
    m_curves.erase(std::remove_if(m_curves.begin(), m_curves.end(),
                                  [](const Curve& curve) { return curve.box.IsVoid(); }),
                   m_curves.end());
    if (m_curves.empty()) {
      return;
    }
    for (const Curve& curve : m_curves) {
      m_all.Add(curve.box);
    }
    m_cells.reserve(m_curves.size());
    double x0 = 0.0;
    double y0 = 0.0;
    double z0 = 0.0;
    double x1 = 0.0;
    double y1 = 0.0;
    double z1 = 0.0;
    m_all.Get(x0, y0, z0, x1, y1, z1);
    m_origin = gp_XYZ(x0, y0, z0);
    const double extent = std::max({x1 - x0, y1 - y0, z1 - z0});
    // About as many cells along the longest side as the square root of the
    // curves' count (a sketch is flat: their number in its plane).
    const double across = std::clamp(std::sqrt(static_cast<double>(m_curves.size())) + 1.0, 1.0, 256.0);
    m_cell = extent > 0.0 ? extent / across : 1.0;
    for (std::size_t at = 0; at < m_curves.size(); ++at) {
      m_curves[at].box.Get(x0, y0, z0, x1, y1, z1);
      const std::array<long, 3> low{index(x0, 0), index(y0, 1), index(z0, 2)};
      const std::array<long, 3> high{index(x1, 0), index(y1, 1), index(z1, 2)};
      const long count = (high[0] - low[0] + 1) * (high[1] - low[1] + 1) * (high[2] - low[2] + 1);
      if (count > kMostCells) {
        m_wide.push_back(at); // asked by every point
        continue;
      }
      for (long i = low[0]; i <= high[0]; ++i) {
        for (long j = low[1]; j <= high[1]; ++j) {
          for (long k = low[2]; k <= high[2]; ++k) {
            m_cells[key(i, j, k)].push_back(at);
          }
        }
      }
    }
  }

  bool empty() const { return m_curves.empty(); }

  // Whether a shown curve passes within the tolerance of the point.
  bool covers(const gp_Pnt& point) const {
    if (m_curves.empty() || m_all.IsOut(point)) {
      return false;
    }
    const auto onCurve = [this, &point](std::size_t at) {
      const Curve& curve = m_curves[at];
      return !curve.box.IsOut(point) && passesNear(curve, point);
    };
    const auto cell = m_cells.find(key(index(point.X(), 0), index(point.Y(), 1), index(point.Z(), 2)));
    if (cell != m_cells.end() && std::any_of(cell->second.begin(), cell->second.end(), onCurve)) {
      return true;
    }
    return std::any_of(m_wide.begin(), m_wide.end(), onCurve);
  }

  // Whether the edge lies on the shown curves all along (its places
  // kOutlineCoverSamples each within the tolerance of one).
  bool coversEdge(const TopoDS_Edge& edge) const {
    if (m_curves.empty() || BRep_Tool::Degenerated(edge)) {
      return false;
    }
    try {
      const BRepAdaptor_Curve curve(edge);
      const double first = curve.FirstParameter();
      const double last = curve.LastParameter();
      if (!(last > first)) {
        return false;
      }
      return std::all_of(kOutlineCoverSamples.begin(), kOutlineCoverSamples.end(),
                         [&](double along) { return covers(curve.Value(first + (last - first) * along)); });
    } catch (const Standard_Failure&) {
      return false;
    }
  }

private:
  // A shown curve: its edge and its box widened by the tolerance (void: it
  // could not be measured, and covers nothing), with its ends and, of a
  // line or a circle's arc, its geometry (mitcad#5495: made once here, not
  // for each of a dense drawing's quarter of a million questions).
  struct Curve {
    TopoDS_Edge edge;
    Bnd_Box box;
    GeomAbs_CurveType type = GeomAbs_OtherCurve;
    gp_Lin line;
    gp_Circ circle;
    double first = 0.0;
    double last = 0.0;
    gp_Pnt start;
    gp_Pnt end;
  };
  void measure(Curve& curve) const {
    try {
      Bnd_Box box;
      BRepBndLib::Add(curve.edge, box);
      if (box.IsVoid()) {
        return;
      }
      const BRepAdaptor_Curve adaptor(curve.edge);
      curve.first = adaptor.FirstParameter();
      curve.last = adaptor.LastParameter();
      curve.start = adaptor.Value(curve.first);
      curve.end = adaptor.Value(curve.last);
      curve.type = adaptor.GetType();
      if (curve.type == GeomAbs_Line) {
        curve.line = adaptor.Line();
      } else if (curve.type == GeomAbs_Circle) {
        curve.circle = adaptor.Circle();
      }
      box.Enlarge(m_tolerance);
      curve.box = box;
    } catch (const Standard_Failure&) {
      // Not measured: its box stays void.
    }
  }
  // A curve in more cells than this is asked by every point instead.
  static constexpr long kMostCells = 1024;
  static constexpr long kMostIndex = (1L << 20) - 1;

  long index(double value, int axis) const {
    const double offset = (value - m_origin.Coord(axis + 1)) / m_cell;
    return static_cast<long>(std::clamp(std::floor(offset), 0.0, static_cast<double>(kMostIndex)));
  }
  static std::uint64_t key(long i, long j, long k) {
    return (static_cast<std::uint64_t>(i) << 42) | (static_cast<std::uint64_t>(j) << 21) |
           static_cast<std::uint64_t>(k);
  }
  bool passesNear(const Curve& curve, const gp_Pnt& point) const {
    const double most = m_tolerance * m_tolerance;
    if (curve.start.SquareDistance(point) <= most || curve.end.SquareDistance(point) <= most) {
      return true;
    }
    try {
      // The nearest place of a whole line or circle, when it lies within
      // the curve's range; beyond it an end, asked above, is the nearest.
      if (curve.type == GeomAbs_Line) {
        const double at = ElCLib::Parameter(curve.line, point);
        return at >= curve.first && at <= curve.last && ElCLib::Value(at, curve.line).SquareDistance(point) <= most;
      }
      if (curve.type == GeomAbs_Circle) {
        const double turn = 2.0 * 3.14159265358979323846;
        const double at = ElCLib::InPeriod(ElCLib::Parameter(curve.circle, point), curve.first, curve.first + turn);
        return at <= curve.last && ElCLib::Value(at, curve.circle).SquareDistance(point) <= most;
      }
      const BRepAdaptor_Curve adaptor(curve.edge);
      const Extrema_ExtPC extrema(point, adaptor);
      if (!extrema.IsDone()) {
        return false;
      }
      for (int i = 1; i <= extrema.NbExt(); ++i) {
        if (extrema.SquareDistance(i) <= most) {
          return true;
        }
      }
    } catch (const Standard_Failure&) {
      // Not found near: the region keeps its outline there.
    }
    return false;
  }

  double m_tolerance;
  std::vector<Curve> m_curves;
  Bnd_Box m_all;
  gp_XYZ m_origin;
  double m_cell = 1.0;
  std::unordered_map<std::uint64_t, std::vector<std::size_t>> m_cells;
  std::vector<std::size_t> m_wide;
};

// A sketch region's presentation (makeProfile) whose outline leaves out the
// edges a shown curve of its sketch lies on (mitcad#5779, GitHub
// mitcad/Mitcad#1817; OcctViewer::coverProfileOutlines): the outline and
// the curve lie at one depth, and where the outline won the depth test it
// showed the free curves' blue in stretches along a fully constrained curve
// as the view turned. There the curve now draws the stroke, in its own
// colour and width; the other edges keep the outline. Its hover is drawn
// from kWholeOutlineMode, with the whole outline in the hover's colour.
// Its picks are FineEdges', unchanged.
class ProfileShape : public FineEdges<AIS_Shape> {
public:
  // The display mode of the regions' hover styles
  // (OcctViewer::styleProfileHovers): shaded, its whole outline drawn.
  static constexpr int kWholeOutlineMode = 7;

  ProfileShape(std::shared_ptr<const ViewEdges> edges, const TopoDS_Shape& face)
      : FineEdges<AIS_Shape>(std::move(edges), face) {
    if (m_edges) {
      for (TopExp_Explorer edge(m_edges->drawn(), TopAbs_EDGE); edge.More(); edge.Next()) {
        ++m_outlineEdges;
      }
    }
  }

  bool AcceptDisplayMode(const int mode) const override {
    return mode == kWholeOutlineMode || FineEdges<AIS_Shape>::AcceptDisplayMode(mode);
  }

  // The copies of its edges (ViewEdges::drawn): its whole outline.
  std::vector<TopoDS_Edge> outline() const {
    std::vector<TopoDS_Edge> edges;
    if (m_edges) {
      edges.reserve(m_outlineEdges);
      for (TopExp_Explorer edge(m_edges->drawn(), TopAbs_EDGE); edge.More(); edge.Next()) {
        edges.push_back(TopoDS::Edge(edge.Current()));
      }
    }
    return edges;
  }

  // The copies its outline leaves to the curves, by their TShapes; whether
  // that changed (its presentation is then to be computed again).
  bool setCovered(std::unordered_set<const TopoDS_TShape*> covered) {
    if (covered == m_covered) {
      return false;
    }
    m_covered = std::move(covered);
    m_outline.Nullify();
    if (m_edges && !m_covered.empty()) {
      TopoDS_Compound outline;
      BRep_Builder builder;
      builder.MakeCompound(outline);
      bool any = false;
      for (TopExp_Explorer edge(m_edges->drawn(), TopAbs_EDGE); edge.More(); edge.Next()) {
        if (m_covered.count(edge.Current().TShape().get()) == 0) {
          builder.Add(outline, edge.Current());
          any = true;
        }
      }
      if (any) {
        m_outline = outline;
      }
    }
    return true;
  }

  // Its outline's edges, and how many of them the curves draw.
  std::size_t outlineEdges() const { return m_outlineEdges; }
  std::size_t coveredEdges() const { return m_covered.size(); }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>& manager,
               const occ::handle<Prs3d_Presentation>& presentation, const int mode) override {
    if (mode == kWholeOutlineMode) {
      FineEdges<AIS_Shape>::Compute(manager, presentation, AIS_Shaded);
      return;
    }
    const occ::handle<Prs3d_Drawer> drawer = Attributes();
    if (mode != AIS_Shaded || m_covered.empty() || !m_edges || drawer.IsNull() || !drawer->FaceBoundaryDraw()) {
      FineEdges<AIS_Shape>::Compute(manager, presentation, mode);
      return;
    }
    // The face without its boundary from its mesh, as FineLines draws it,
    // then the outline's edges no curve draws.
    drawer->SetFaceBoundaryDraw(false);
    AIS_Shape::Compute(manager, presentation, mode);
    drawer->SetFaceBoundaryDraw(true);
    drawViewEdges(presentation, m_outline, drawer, drawer->FaceBoundaryAspect());
  }

private:
  std::unordered_set<const TopoDS_TShape*> m_covered;
  TopoDS_Shape m_outline; // null when the curves draw all of it
  std::size_t m_outlineEdges = 0;
};

occ::handle<AIS_Shape> makeProfile(const TopoDS_Shape& face, const ProfileFillLook& look) {
  occ::handle<AIS_Shape> profile = new ProfileShape(std::make_shared<const ViewEdges>(face), face);
  profile->SetColor(occtColor(look.fill()));
  profile->SetTransparency(look.transparency());
  // In front of a body face the sketch lies on.
  profile->Attributes()->ShadingAspect()->Aspect()->SetPolygonOffsets(Aspect_POM_Fill, -1.0f,
                                                                      -2.0f);
  const occ::handle<Prs3d_Drawer>& drawer = profile->Attributes();
  drawer->SetFaceBoundaryDraw(true);
  drawer->SetFaceBoundaryAspect(new Prs3d_LineAspect(kSketchColor, Aspect_TOL_SOLID, 2.0));
  return profile;
}

// A Windows precision touchpad's three-finger slide (mitcad#3624,
// platform/PrecisionTouchpad.hpp): its begin goes to the view under the
// pointer, in an active window, while the slide can be told apart (a
// precision touchpad and Windows' own three-finger swipes set to Nothing:
// Offered), and its steps and end to the same view, as the pan gestures
// that Linux's platforms give for three fingers (nativeGesture,
// threeFingerSlide). A slide begun elsewhere (another widget, a panel over
// the view) moves nothing.
void routeTouchpadStep(const ThreeFingerStep& step) {
  static QPointer<OcctViewer> target;
  static QElapsedTimer clock;
  if (!clock.isValid()) {
    clock.start();
  }
  if (step.kind == ThreeFingerStep::Kind::Begin) {
    target = nullptr;
    if (currentThreeFingerScrollOffer() != ThreeFingerOffer::Offered) {
      return;
    }
    auto* viewer = qobject_cast<OcctViewer*>(QApplication::widgetAt(QCursor::pos()));
    if (viewer == nullptr || !viewer->isActiveWindow()) {
      return;
    }
    target = viewer;
  }
  if (!target) {
    return;
  }
  const QPointF at = target->mapFromGlobal(QPointF(QCursor::pos()));
  deliverThreeFingerStep(target, at, step, static_cast<quint64>(clock.elapsed()));
  if (step.kind == ThreeFingerStep::Kind::End) {
    target = nullptr;
  }
}

} // namespace

bool sameTransformation(const gp_Trsf& a, const gp_Trsf& b) {
  for (int row = 1; row <= 3; ++row) {
    for (int column = 1; column <= 4; ++column) {
      if (std::abs(a.Value(row, column) - b.Value(row, column)) > 1e-12) {
        return false;
      }
    }
  }
  return true;
}

// Lets the view pick only what the active filter accepts, so that the
// highlight under the mouse already shows what a click would select.
class OcctViewer::Filter : public SelectMgr_Filter {
  DEFINE_STANDARD_RTTI_INLINE(OcctViewer::Filter, SelectMgr_Filter)

public:
  explicit Filter(const OcctViewer* viewer) : m_owner(viewer) {}

  bool IsOk(const occ::handle<SelectMgr_EntityOwner>& owner) const override {
    return m_owner->accepts(owner);
  }

private:
  const OcctViewer* m_owner;
};

struct OcctViewer::Occluder {
  TopoDS_Shape placed; // the body where its occurrence puts it
  Bnd_Box box;
  // Made the first time a line passes the box (it classifies every face).
  std::unique_ptr<IntCurvesFace_ShapeIntersector> intersector;
  // occluded()'s faces (mitcad#5772): each face's box, from its geometry
  // with its tolerances and room to spare, and its intersector, made the
  // first time a line passes that box. A line of sight is tried only
  // against the faces whose boxes it passes: the whole body's intersector
  // tried every face, a plane of the body that the line crosses classified
  // where (mitcad#5766: an edge's sight test in each pick place search's
  // pixel near an edge, most of the search's time).
  struct Face {
    TopoDS_Face face;
    Bnd_Box box; // void: tried whatever the line
    occ::handle<IntCurvesFace_Intersector> intersector;
  };
  std::vector<Face> faces;
  bool facesListed = false;
};

namespace {

// The views' frame clock (mitcad#5649): nanoseconds since its first use,
// for the frame swap's line, which tells the time before a frame was drawn
// from the time drawing it (OcctViewer::FrameDrawing).
qint64 frameClockNs() {
  static const QElapsedTimer clock = [] {
    QElapsedTimer started;
    started.start();
    return started;
  }();
  return clock.nsecsElapsed();
}

// The 3D views alive, in the order they were made (mitcad#5171): a view
// that lets go of its OpenGL context tells the others
// (OcctViewer::noteOtherViewGone). The GUI thread's only.
std::vector<OcctViewer*>& liveViews() {
  static std::vector<OcctViewer*> views;
  return views;
}

// The number the next view made gets in the log.
int nextViewNumber() {
  static int made = 0;
  return ++made;
}

} // namespace

OcctViewer::OcctViewer(QWidget* parent) : QOpenGLWidget(parent) {
  m_viewNumber = nextViewNumber();
  if (headlessUiTest()) {
    QSizePolicy policy = sizePolicy();
    policy.setRetainSizeWhenHidden(true);
    setSizePolicy(policy);
    setVisible(false);
    watchHeadlessParent();
  }
  // The presentations' triangulations (BRepMesh through AIS) mesh the faces
  // of a shape on all cores instead of one after another (W1: a design of
  // many bodies displayed several times faster).
  BRepMesh_IncrementalMesh::SetParallelDefault(true);
  // And bound each face's triangles (mitcad#398): a sphere face of metres
  // took millions at the view's 0.01 mm and froze the window.
  useViewMeshing();
  const occ::handle<Aspect_DisplayConnection> display = new Aspect_DisplayConnection();
#ifdef MITCAD_OCCT_EGL
  const occ::handle<OpenGl_GraphicDriver> driver = new QtEglGraphicDriver(display);
#else
  const occ::handle<OpenGl_GraphicDriver> driver = new BodyStencilDriver(display, false);
#endif
  driver->ChangeOptions().buffersNoSwap = true;      // Qt swaps the buffers
  driver->ChangeOptions().buffersOpaqueAlpha = true; // keep Qt's framebuffer opaque
  driver->ChangeOptions().useSystemBuffer = false;   // always render into FBOs
#ifdef _WIN32
  // MITCAD_DIAG_SWAP_INTERVAL (mitcad#2874) for OCCT too: each attach sets
  // its swap interval, 1 by default, on Qt's context then current
  // (OpenGl_Window::Init calls wglSwapIntervalEXT), over the one Qt's
  // format asked for (viewportSurfaceFormat).
  if (const int interval = present::diagSwapInterval(); interval >= 0) {
    driver->ChangeOptions().swapInterval = interval;
    static bool told = false;
    if (!told) {
      told = true;
      qInfo().noquote() << QStringLiteral("3D view: OCCT's swap interval %1 (MITCAD_DIAG_SWAP_INTERVAL)").arg(interval);
    }
  }
#endif
#ifdef Q_OS_MACOS
  // Qt's context is a core profile (viewportSurfaceFormat()); OCCT must not ask
  // for a compatibility one.
  driver->ChangeOptions().contextCompatible = false;
#endif

  m_viewer = new V3d_Viewer(driver);
  // Three directional lights that turn with the camera (headlights: their
  // directions are in the camera's frame) and an ambient light instead of
  // OCCT's default headlight, which lights all three faces of an isometric
  // view equally (mitcad#4698, view/ViewLighting.hpp). One key light of full
  // strength (before mitcad#4698) gave a face turned to it 109 % of what a
  // white face can show and the material's highlight up to 99 % more: the
  // faces near its half-way vector washed out to white as the view turned
  // (the bodies' weaker neutral highlight since mitcad#4846: setBodyHighlight).
  // Kept, so that Light sources (setLighting) and the dark
  // theme's gentler brightness (setShadedBrightness, mitcad#3285) set them.
  m_ambientLight = new V3d_AmbientLight();
  m_viewer->AddLight(m_ambientLight);
  for (occ::handle<V3d_Light>& light : m_directionalLights) {
    light = new V3d_DirectionalLight(gp_Dir(0.0, 0.0, -1.0), Quantity_Color(), true);
    m_viewer->AddLight(light);
  }
  // The orientation cube's own lights, the same kinds, kept out of the
  // viewer's list: only the cube's layer lights with them (mitcad#5368).
  m_cubeLights = new Graphic3d_LightSet();
  m_cubeAmbientLight = new V3d_AmbientLight();
  m_cubeLights->Add(m_cubeAmbientLight);
  for (occ::handle<V3d_Light>& light : m_cubeDirectionalLights) {
    light = new V3d_DirectionalLight(gp_Dir(0.0, 0.0, -1.0), Quantity_Color(), true);
    m_cubeLights->Add(light);
  }
  applyLights();
  m_viewer->SetLightOn();
  // The layout grid under everything else: drawn first, without depth.
  Graphic3d_ZLayerSettings underlay;
  underlay.SetName("layout grid");
  underlay.SetEnableDepthTest(false);
  underlay.SetEnableDepthWrite(false);
  m_viewer->InsertLayerBefore(m_gridLayer, underlay, Graphic3d_ZLayerId_Default);
  // The hidden-edge styles: edges behind faces are drawn dashed without a
  // depth test, then the edges in sight over them against the faces' depth.
  // Depth writes stay on (OpenGL writes no depth without the test anyway):
  // layers that share the depth buffer and its writes are one group for
  // picking, so highlights in the top layer do not win over closer items.
  Graphic3d_ZLayerSettings hidden;
  hidden.SetName("hidden edges");
  hidden.SetEnableDepthTest(false);
  hidden.SetClearDepth(false);
  m_viewer->InsertLayerAfter(m_hiddenLayer, hidden, Graphic3d_ZLayerId_Default);
  Graphic3d_ZLayerSettings inSight;
  inSight.SetName("visible edges");
  inSight.SetClearDepth(false);
  m_viewer->InsertLayerAfter(m_edgeLayer, inSight, m_hiddenLayer);
  // The halos of sketch entities (mitcad#302): drawn just before the top
  // layer that holds the entities, against the scene's depth as they are.
  // Immediate, as the top layer is: OCCT blends the see-through faces of
  // the layers that are not immediate (a sketch's profiles) after all of
  // them, so a halo there was washed out by the profile it borders, and on
  // a face every curve borders one (mitcad#1138, mitcad#1159).
  Graphic3d_ZLayerSettings sketchHalos;
  sketchHalos.SetName("sketch halos");
  sketchHalos.SetImmediate(true);
  sketchHalos.SetClearDepth(false);
  m_viewer->InsertLayerBefore(m_sketchHaloLayer, sketchHalos, Graphic3d_ZLayerId_Top);
  // The sketch points and their selection highlights (mitcad#897): just
  // after the top layer, so that a point's marker is drawn over the
  // selection and hover highlights of the curve it lies on. In the top
  // layer with them, at the same depth, the wider highlight line was drawn
  // after the marker and covered it (a selected spline's fit points could
  // not be seen). Immediate, as the top layer is: OCCT draws the immediate
  // layers after all the others, so a layer that is not would come before
  // the top layer wherever it is in the list. Against the scene's depth as
  // the top layer, so that the model hides points behind it as before; its
  // depth writes stay on, so it is one group with the top layer for picking.
  Graphic3d_ZLayerSettings sketchPoints;
  sketchPoints.SetName("sketch points");
  sketchPoints.SetImmediate(true);
  sketchPoints.SetClearDepth(false);
  m_viewer->InsertLayerAfter(m_sketchPointLayer, sketchPoints, Graphic3d_ZLayerId_Top);
  // The edited sketch through the bodies (mitcad#1762): faint copies of its
  // curves and points just after the points' layer, without depth, so that
  // what a body hides shows through it. In sight, the entity drawn before
  // in the same colour lies under its copy, which blends into it. The copy
  // writes no depth (without the test OCCT draws with every depth passing
  // and would write the hidden line's depth). Immediate, as the layers
  // around it are: after the points' layer the picking groups change only
  // where they did (the input lines' layer that follows writes no depth
  // either), and it holds nothing that can be picked. Outside sketch mode it
  // holds every shown sketch's copies and its profiles' faint fills
  // (mitcad#1931, setSketchesThroughBodies).
  Graphic3d_ZLayerSettings sketchThrough;
  sketchThrough.SetName("edited sketch, through the bodies");
  sketchThrough.SetImmediate(true);
  sketchThrough.SetEnableDepthTest(false);
  sketchThrough.SetEnableDepthWrite(false);
  sketchThrough.SetClearDepth(false);
  m_viewer->InsertLayerAfter(m_sketchThroughLayer, sketchThrough, m_sketchPointLayer);
  // The selection through the bodies (mitcad#1956, setSelectionThroughBodies):
  // faint dashed copies of the selected items, after the sketches' copies,
  // set up as their layer is (no depth test, no depth writes, immediate,
  // nothing pickable), so that a body in front of a selected face, edge,
  // profile or sketch entity no longer hides that it is selected.
  Graphic3d_ZLayerSettings selectionThrough;
  selectionThrough.SetName("selection, through the bodies");
  selectionThrough.SetImmediate(true);
  selectionThrough.SetEnableDepthTest(false);
  selectionThrough.SetEnableDepthWrite(false);
  selectionThrough.SetClearDepth(false);
  m_viewer->InsertLayerAfter(m_selectionThroughLayer, selectionThrough, m_sketchThroughLayer);
  // Image references drawn through the bodies (mitcad#782): over the
  // bodies and their edges, without depth, before the sketches, their
  // halos, previews and highlights, so that what is traced stays on top.
  // Depth writes stay on, as the hidden edges' do: a layer between the
  // default and the top layer that writes no depth splits them into two
  // groups for picking, and highlights in the top layer (a picked origin
  // plane or profile) then win over closer items. The images write no
  // depth all the same: they are blended, drawn in OCCT's transparent pass,
  // which turns depth writes off.
  Graphic3d_ZLayerSettings images;
  images.SetName("image references");
  images.SetEnableDepthTest(false);
  images.SetClearDepth(false);
  m_viewer->InsertLayerBefore(m_imageLayer, images, m_sketchHaloLayer);
  // The sketch regions on offer while an input takes profiles
  // (setProfilesFirst, mitcad#1222), with their selection highlights and
  // hover: through the bodies, as the images, so that a region whose plane
  // lies inside or behind a body shows where a click picks it. Depth writes
  // stay on, as the images' do, so that the layer stays in the bodies'
  // group for picking (PickContext's setPickAhead orders the regions
  // there); the see-through faces are blended and write no depth anyway.
  Graphic3d_ZLayerSettings profilesOnOffer;
  profilesOnOffer.SetName("profiles on offer");
  profilesOnOffer.SetEnableDepthTest(false);
  profilesOnOffer.SetClearDepth(false);
  m_viewer->InsertLayerAfter(m_profileLayer, profilesOnOffer, m_imageLayer);
  // The origin planes while Create Sketch waits for a plane
  // (setOriginPlanesOver, mitcad#4299), with their hover and the plane pick
  // cue: over the bodies, as the regions on offer, so that planes inside a
  // body show where a click picks them. Set up as the regions' layer (no
  // depth test, depth writes on), so that it stays in the bodies' group for
  // picking, where PickContext's setPickAhead orders the planes; their
  // see-through fills are blended and write no depth anyway.
  Graphic3d_ZLayerSettings originPlanesOver;
  originPlanesOver.SetName("origin planes over the bodies");
  originPlanesOver.SetEnableDepthTest(false);
  originPlanesOver.SetClearDepth(false);
  m_viewer->InsertLayerAfter(m_originPlaneLayer, originPlanesOver, m_profileLayer);
  // A feature's input lines where they were (mitcad#957), in two layers of
  // their own after the top layer and the points' layer, before the
  // topmost one. First their dashed copy, without depth: over the bodies,
  // their edges and the top layer's see-through faces. Then the line in
  // sight, against the scene's depth, which covers the copy where nothing
  // hides it; only the parts a solid hides show dashed.
  // The copy writes no depth: without the test OCCT draws with every depth
  // passing and would write the hidden line's depth, through which faces
  // behind the solid would show over it. Both are immediate, as the top
  // layer is: OCCT lists (and picks by) the layers that are not immediate
  // first, and one that writes no depth starts a new group for picking, so
  // that layer before the top one split the bodies' group from the top
  // layer's, whose selection highlights then won over the profiles and
  // faces under them (the profile picks of tools/ui-profile-split-test.sh).
  // Here the groups change only after the points' layer.
  Graphic3d_ZLayerSettings inputLines;
  inputLines.SetName("feature input lines, hidden");
  inputLines.SetImmediate(true);
  inputLines.SetEnableDepthTest(false);
  inputLines.SetEnableDepthWrite(false);
  inputLines.SetClearDepth(false);
  m_viewer->InsertLayerBefore(m_inputLineLayer, inputLines, Graphic3d_ZLayerId_Topmost);
  Graphic3d_ZLayerSettings inputLinesInSight;
  inputLinesInSight.SetName("feature input lines, in sight");
  inputLinesInSight.SetImmediate(true);
  inputLinesInSight.SetClearDepth(false);
  m_viewer->InsertLayerBefore(m_inputLineSightLayer, inputLinesInSight, Graphic3d_ZLayerId_Topmost);
  // The bodies of a browser row under the pointer (mitcad#1022), through
  // everything: without depth, after the input lines, before the topmost
  // layer. Immediate, as the top layer is, so that a hover redraws only
  // the immediate layers over the frame kept. It writes no depth and holds
  // nothing that can be picked: the picking groups before it stay as they
  // are.
  Graphic3d_ZLayerSettings browserHover;
  browserHover.SetName("browser hover, through");
  browserHover.SetImmediate(true);
  browserHover.SetEnableDepthTest(false);
  browserHover.SetEnableDepthWrite(false);
  browserHover.SetClearDepth(false);
  m_viewer->InsertLayerBefore(m_browserHoverLayer, browserHover, Graphic3d_ZLayerId_Topmost);
  // Shaded with Hidden Edges on Hover's revealed body (mitcad#5425): its
  // edges in two layers just before the sketch halos and the top layer, as
  // Shaded with Hidden Edges draws them. First all of them in the
  // hidden-edge colour without a depth test, over its faces and what hides
  // it; then those in sight against the scene's depth (its faces are in
  // it), which cover the first where nothing hides them. Before the top
  // layer, so that the face, edge or vertex hover and the selection lie
  // over them. Immediate, as the top layer is (OCCT draws the immediate
  // layers after all the others, over the frame kept). Depth writes stay on,
  // as the hidden edges' layer's (without the test OpenGL writes none):
  // before the top layer, a layer that writes no depth would split the
  // bodies' picking group from the top layer's. Nothing in them is picked.
  Graphic3d_ZLayerSettings revealHidden;
  revealHidden.SetName("hover reveal, edges behind faces");
  revealHidden.SetImmediate(true);
  revealHidden.SetEnableDepthTest(false);
  revealHidden.SetClearDepth(false);
  m_viewer->InsertLayerBefore(m_hoverRevealHiddenLayer, revealHidden, m_sketchHaloLayer);
  Graphic3d_ZLayerSettings revealSight;
  revealSight.SetName("hover reveal, edges in sight");
  revealSight.SetImmediate(true);
  revealSight.SetClearDepth(false);
  m_viewer->InsertLayerBefore(m_hoverRevealSightLayer, revealSight, m_sketchHaloLayer);
  // The rendered view (docs/rendering.md, "Overlays in depth"): the bodies
  // in a layer of their own, then the rendered image over the whole view
  // without depth (it covers their colour, their depth stays), then the
  // default layer's sketches, datums and previews, which the bodies' depth
  // hides as in the shaded view.
  Graphic3d_ZLayerSettings renderedBodies;
  renderedBodies.SetName("rendered bodies");
  renderedBodies.SetClearDepth(false);
  m_viewer->InsertLayerBefore(m_renderedBodyLayer, renderedBodies, Graphic3d_ZLayerId_Default);
  Graphic3d_ZLayerSettings renderedImage;
  renderedImage.SetName("rendered image");
  renderedImage.SetEnableDepthTest(false);
  renderedImage.SetEnableDepthWrite(false);
  renderedImage.SetClearDepth(false);
  m_viewer->InsertLayerBefore(m_renderedImageLayer, renderedImage, Graphic3d_ZLayerId_Default);
  m_renderedQuad = new RenderedImageQuad();
  // The CAM setups' work zeros (mitcad#2762, setCamWorkZeros): after the
  // topmost layer, with a depth of their own, so that the bodies, the
  // uncut stock and Simulate's stock and toolpaths (topmost) never hide
  // them. Immediate, as the topmost layer is (OCCT draws the immediate
  // layers after the others). It holds nothing that can be picked: the
  // picking groups before it stay as they are.
  Graphic3d_ZLayerSettings camWorkZeros;
  camWorkZeros.SetName("CAM work zeros");
  // Not immediate for a diagnosis (MITCAD_DIAG_NO_CAM_LAYER, mitcad#2874):
  // the work zeros are then drawn with the scene in its full frames, before
  // the immediate layers, and the view has only OCCT's own immediate layers
  // as before cbcb8c385e. The layer stays, so that setCamWorkZeros works.
  if (present::diagSwitch("NO_CAM_LAYER")) {
    static bool told = false;
    if (!told) {
      told = true;
      qInfo().noquote() << QStringLiteral("3D view: CAM work zeros layer not immediate (MITCAD_DIAG_NO_CAM_LAYER)");
    }
  } else {
    camWorkZeros.SetImmediate(true);
  }
  camWorkZeros.SetClearDepth(true);
  m_viewer->InsertLayerAfter(m_camWorkZeroLayer, camWorkZeros, Graphic3d_ZLayerId_Topmost);
  // The orientation cube (mitcad#5368): the topmost layer's settings, its
  // layer before mitcad#5368 (AIS_ViewCube's), with lights of its own, so
  // that Light sources never changes the cube's colours. Right after the
  // topmost layer, before the work zeros, as the cube was drawn. It clears
  // the depth as the topmost layer does: the cube in its corner over what
  // the topmost layer drew there, and first in picks there, as it is drawn.
  Graphic3d_ZLayerSettings cubeSettings = m_viewer->ZLayerSettings(Graphic3d_ZLayerId_Topmost);
  cubeSettings.SetName("orientation cube");
  cubeSettings.SetLights(m_cubeLights);
  m_viewer->InsertLayerBefore(m_cubeLayer, cubeSettings, m_camWorkZeroLayer);
  // The selection's face fills (mitcad#5809, drawHighlight): see-through
  // fills of selected faces, features' faces and bodies, and a selected
  // body's face shadows (drawHighlightShadows), blended with the bodies'
  // own frame, right over the faces drawn in it, last of the layers that
  // are not immediate (after the origin planes over the bodies). In the top
  // layer they were blended in each redraw of the immediate layers over
  // OCCT's copy of that frame (OpenGl_View::blitBuffers). A reported frame
  // (Mesa with a Radeon RX 580, four samples) had the fill blended twice in
  // 8 x 8 pixel blocks on the GPU's own tile grid along the face's triangle
  // edges (each block's colour is the fill over the filled face): the frame
  // under the immediate layers held the fill there already, a coarse
  // pattern of the triangles across a selected face. Here a redraw of the
  // immediate layers (a hover) copies the fill with the frame and blends
  // nothing again, and a full redraw blends it once over the faces. The
  // depth they meet is the bodies' depth as the top layer met it (the
  // frame's finish puts it back, view/BodyStencil.hpp), with the same fill
  // offset; their boundaries and every line stay in the top layer. Depth
  // writes stay on, as the images' layer's: a layer between the default
  // and the top layer that writes none splits the bodies' picking group
  // (nothing in this one is picked; the see-through fills write no depth
  // anyway).
  Graphic3d_ZLayerSettings selectionFills;
  selectionFills.SetName("selection fills");
  selectionFills.SetClearDepth(false);
  m_viewer->InsertLayerAfter(m_selectionFillLayer, selectionFills, m_originPlaneLayer);
  // A selected whole body's faint faces through the bodies (mitcad#1956),
  // right over the fills, without a depth test. Not immediate, as the fills:
  // in the immediate layer of the other copies every body's triangles were
  // drawn again for each hover and each move of the pointer, half a second
  // for 22 bodies and five for 494 under a software renderer (mitcad#6488).
  // Depth writes stay on, as the fills' layer's (picking groups); the faces
  // are see-through, drawn in OCCT's transparent pass, which writes none.
  Graphic3d_ZLayerSettings selectionThroughFills;
  selectionThroughFills.SetName("selection fills, through the bodies");
  selectionThroughFills.SetEnableDepthTest(false);
  selectionThroughFills.SetClearDepth(false);
  m_viewer->InsertLayerAfter(m_selectionThroughFillLayer, selectionThroughFills, m_selectionFillLayer);

  m_context = makePickContext(m_viewer);
  m_sketchBatches = std::make_unique<SketchEntityBatches>(m_context); // mitcad#5257
  // The active component first in picks (mitcad#420): its items before
  // nearer ones of other components.
  mitcad::setPickPriority(m_context, [this](const occ::handle<SelectMgr_EntityOwner>& owner) {
    if (!m_activePickPriority || !m_activeScope.on || owner.IsNull()) {
      return true; // no preference: the order by depth
    }
    // The origin planes drawn over the bodies (setOriginPlanesOver,
    // mitcad#4299) stay where setPickAhead put them: before what lies in
    // front of them.
    if (isOriginPlaneOver(owner)) {
      return true;
    }
    // Planes by their depth (setPlanesByDepth): the origin's planes count
    // as the active component's, but a face of another component in front
    // of them is the pick (mitcad#762).
    if (m_planesByDepth) {
      const auto item = itemFor(owner);
      if (item && item->kind == SelectKind::Plane) {
        return false;
      }
    }
    // What is not the model's (the orientation cube) keeps its place.
    const auto info = m_pickInfo.find(dynamic_cast<const AIS_InteractiveObject*>(owner->Selectable().get()));
    if (info == m_pickInfo.end()) {
      return true;
    }
    // A transparent body stays behind what it lets through (mitcad#1093).
    return !outsideActive(info->second.item) && !isTransparentPick(info->second.item);
  });
  // Construction planes behind the model while a placement input takes
  // picks (mitcad#656, setPlanesBehind); transparent bodies, their faces,
  // edges and vertices and their highlights behind everything else
  // (mitcad#1093): a click goes through them to what lies behind, and
  // takes them where nothing else is under the cursor.
  mitcad::setPickLast(m_context, [this](const occ::handle<SelectMgr_EntityOwner>& owner) {
    if (owner.IsNull()) {
      return false;
    }
    if (!m_transparentBodies.empty()) {
      const auto info = m_pickInfo.find(dynamic_cast<const AIS_InteractiveObject*>(owner->Selectable().get()));
      if (info != m_pickInfo.end() && isTransparentPick(info->second.item)) {
        return true;
      }
    }
    // Not the origin planes drawn over the bodies (setOriginPlanesOver,
    // mitcad#4299).
    if (!m_planesBehind || isOriginPlaneOver(owner)) {
      return false;
    }
    const auto item = itemFor(owner);
    return item && item->kind == SelectKind::Plane;
  });
  // Sketch curves and points behind the bodies' faces, edges and vertices
  // while an input asks for it (mitcad#869, setSketchesBehind); sketch
  // curves and points behind the sketch regions while an input takes both
  // (mitcad#3447, mitcad#4179, setCurvesBehindProfiles).
  mitcad::setPickYield(
      m_context,
      [this](const occ::handle<SelectMgr_EntityOwner>& owner) {
        if ((!m_sketchesBehind && !m_curvesBehindProfiles && !m_textOutlinesBehindLetters) || owner.IsNull()) {
          return false;
        }
        const auto info =
            m_pickInfo.find(dynamic_cast<const AIS_InteractiveObject*>(owner->Selectable().get()));
        if (info == m_pickInfo.end()) {
          return false;
        }
        const SelectionItem& item = info->second.item;
        // A text's outline behind its letters and counters (mitcad#4339).
        if (m_textOutlinesBehindLetters && isTextOutline(item)) {
          return true;
        }
        // A sketch's points behind the regions too, of any sketch (mitcad#4179:
        // a circle's center, and a path's points over a small profile).
        if (m_curvesBehindProfiles &&
            (item.kind == SelectKind::SketchCurve || item.kind == SelectKind::SketchPoint)) {
          return true;
        }
        return m_sketchesBehind &&
               (item.kind == SelectKind::SketchCurve || item.kind == SelectKind::SketchPoint) &&
               (m_sketchKept.isEmpty() || item.owner != m_sketchKept);
      },
      [this](const occ::handle<SelectMgr_EntityOwner>& owner) {
        if ((!m_sketchesBehind && !m_curvesBehindProfiles && !m_textOutlinesBehindLetters) || owner.IsNull()) {
          return false;
        }
        // A body's face, edge or vertex, or the whole body; a sketch
        // region (mitcad#3447); a text's letter or counter (mitcad#4339).
        const auto info =
            m_pickInfo.find(dynamic_cast<const AIS_InteractiveObject*>(owner->Selectable().get()));
        if (info == m_pickInfo.end()) {
          return false;
        }
        return (m_sketchesBehind && info->second.body != nullptr) ||
               (m_curvesBehindProfiles && info->second.item.kind == SelectKind::Profile) ||
               (m_textOutlinesBehindLetters && isTextRegion(info->second.item));
      });
  // The sketch regions on offer before the faces, bodies and planes in
  // front of them while an input takes profiles (mitcad#1222,
  // setProfilesFirst); the origin planes drawn over the bodies before
  // every other item of the model in front of them while Create Sketch
  // waits for a plane (mitcad#4299, setOriginPlanesOver).
  mitcad::setPickAhead(
      m_context,
      [this](const occ::handle<SelectMgr_EntityOwner>& owner) {
        if (owner.IsNull()) {
          return false;
        }
        if (isOriginPlaneOver(owner)) {
          return true;
        }
        if (!m_profilesFirst) {
          return false;
        }
        const auto info =
            m_pickInfo.find(dynamic_cast<const AIS_InteractiveObject*>(owner->Selectable().get()));
        return info != m_pickInfo.end() && info->second.item.kind == SelectKind::Profile;
      },
      [this](const occ::handle<SelectMgr_EntityOwner>& owner) {
        if ((!m_profilesFirst && !m_originPlanesOver) || owner.IsNull()) {
          return false;
        }
        const auto item = itemFor(owner);
        if (!item) {
          return false; // not the model's (the orientation cube)
        }
        if (m_originPlanesOver && !isOriginPlaneOver(owner)) {
          return true;
        }
        return m_profilesFirst && (item->kind == SelectKind::Face || item->kind == SelectKind::Body ||
                                   item->kind == SelectKind::Plane);
      });
  // In sketch mode the edited sketch's curves and points before the other
  // items of the model under the cursor, also nearer ones (mitcad#2729: a
  // curve of the face's outline under a boss's top edge in the top view);
  // not while an input puts sketches behind the bodies or takes profiles.
  // While an input takes profiles and names a sketch whose regions go first
  // (setProfilesOfFirst, mitcad#5378: Extrude's Sketch), that sketch's
  // regions before another sketch's region found first under the cursor
  // (sketches made of the same curves, on top of each other); the edited
  // sketch's rule is off then (editedSketchPickItem).
  mitcad::setPickSketchFirst(
      m_context,
      [this](const occ::handle<SelectMgr_EntityOwner>& owner) {
        if (profileOfFirstSketch(owner, true)) {
          return true;
        }
        const SelectionItem* item = editedSketchPickItem(owner);
        return item != nullptr && (item->kind == SelectKind::SketchCurve || item->kind == SelectKind::SketchPoint) &&
               item->owner == m_throughSketch;
      },
      [this](const occ::handle<SelectMgr_EntityOwner>& owner) {
        if (profileOfFirstSketch(owner, false)) {
          return true;
        }
        const SelectionItem* item = editedSketchPickItem(owner);
        return item != nullptr &&
               !((item->kind == SelectKind::SketchCurve || item->kind == SelectKind::SketchPoint) &&
                 item->owner == m_throughSketch);
      });
  mitcad::setPickSources(m_context, [this](const occ::handle<SelectMgr_EntityOwner>& owner)
      -> const SelectMgr_SelectableObject* {
    const auto* selectable = owner->Selectable().get();
    const auto info = m_pickInfo.find(dynamic_cast<const AIS_InteractiveObject*>(selectable));
    if (info == m_pickInfo.end() || !info->second.body) { return selectable; }
    const SelectionItem& item = info->second.item;
    // All overlays of this exact body occurrence share the same pick
    // identity, even when the preview no longer displays the source body.
    for (const auto& [object, other] : m_pickInfo) {
      if (other.body && other.item.owner == item.owner && other.item.occurrence == item.occurrence &&
          other.body->occt().IsSame(info->second.body->occt())) {
        return object;
      }
    }
    return selectable;
  });
  mitcad::setPickCovers(m_context, [this](const occ::handle<SelectMgr_EntityOwner>& owner)
      -> const SelectMgr_SelectableObject* {
    const auto info = m_pickInfo.find(dynamic_cast<const AIS_InteractiveObject*>(owner->Selectable().get()));
    if (info == m_pickInfo.end() || !info->second.highlight || !info->second.body) { return nullptr; }
    const SelectionItem& item = info->second.item;
    // The body a command's preview shows changed under the overlay: its
    // own shape is no longer the overlay's original topology.
    for (const auto& [object, other] : m_pickInfo) {
      if (!other.highlight && other.body && other.item.owner == item.owner &&
          other.item.occurrence == item.occurrence && !other.body->occt().IsSame(info->second.body->occt())) {
        return object;
      }
    }
    return nullptr;
  });
  // The names of MITCAD_LOG_PICK_RAY's lines (mitcad#3583): the item, its
  // occurrence and its object (a body and its selection overlay differ).
  mitcad::setPickNamer(m_context, [this](const occ::handle<SelectMgr_EntityOwner>& owner) {
    const std::optional<SelectionItem> item = itemFor(owner);
    const auto* object = owner->Selectable().get();
    const bool overlay = [&] {
      const auto info = m_pickInfo.find(dynamic_cast<const AIS_InteractiveObject*>(object));
      return info != m_pickInfo.end() && info->second.highlight;
    }();
    const QString text =
        item ? QStringLiteral("%1 %2/%3%4%5")
                   .arg(SelectionItem::kindName(item->kind), item->owner, item->name,
                        item->occurrence.isEmpty() ? QString() : QStringLiteral(" in ") + item->occurrence,
                        overlay ? QStringLiteral(" (overlay)") : QString())
             : QStringLiteral("unnamed item");
    return text.toStdString();
  });
  // The faces that hide the edges behind them from a click and the hover
  // (mitcad#5209): a body's own object drawn opaque, in a style that draws
  // its faces (plain Wireframe draws none, the paper styles draw them in
  // the background's colour). Previews, ghosts, inactive, transparent,
  // faded and Translucent bodies are see-through (their presentations'
  // transparency), as occluded() has them; selection overlays lie on
  // their body's faces.
  mitcad::setPickOccluders(m_context, [this](const occ::handle<SelectMgr_EntityOwner>& owner) {
    if (m_visualStyle == VisualStyle::Wireframe || !owner->HasSelectable()) {
      return false;
    }
    const auto* object = dynamic_cast<const AIS_InteractiveObject*>(owner->Selectable().get());
    const auto info = m_pickInfo.find(object);
    return object != nullptr && info != m_pickInfo.end() && info->second.body && !info->second.highlight &&
           object->Transparency() <= 0.0;
  });
  m_context->SetPixelTolerance(qRound(kPickTolerance * devicePixelRatioF()));
  m_pickFilter = new Filter(this);
  m_context->AddFilter(m_pickFilter);
  // The hover of a sketch point, in the points' layer (mitcad#897): in the
  // top layer, under the plain marker drawn after it, it would not show.
  // Linked to OCCT's own hover style for the aspects it does not set.
  m_sketchPointHover = new Prs3d_Drawer();
  m_sketchPointHover->SetLink(m_context->HighlightStyle(Prs3d_TypeOfHighlight_Dynamic));
  // The hover of a region on offer, in the regions' layer (mitcad#1222).
  m_profileHover = new Prs3d_Drawer();
  m_profileHover->SetLink(m_context->HighlightStyle(Prs3d_TypeOfHighlight_Dynamic));
  // The hover of a region elsewhere, in the top layer as OCCT's own, its
  // fill no more opaque than the regions' (Preferences › Sketch › Profile
  // fill, mitcad#4496; styleProfileHovers).
  m_profileSightHover = new Prs3d_Drawer();
  m_profileSightHover->SetLink(m_context->HighlightStyle(Prs3d_TypeOfHighlight_Dynamic));
  m_profileFillLook = savedProfileFillLook();
  // The hover of an origin plane drawn over the bodies, in their layer
  // (mitcad#4299).
  m_originPlaneHover = new Prs3d_Drawer();
  m_originPlaneHover->SetLink(m_context->HighlightStyle(Prs3d_TypeOfHighlight_Dynamic));
  // The selection's colour and the highlights' line widths (Preferences ›
  // Display, mitcad#1803) at the ratio of the screen the view starts on.
  m_selectionLook = savedSelectionLook();
  // The fully constrained curves' style (Preferences › Sketch, mitcad#3201).
  m_constrainedLook = savedConstrainedCurveLook();
  // Plane color and Construction curve color (Preferences, mitcad#4680).
  m_planeColor = savedPlaneColor();
  m_constructionColor = savedConstructionCurveColor();
  // The projected curves' line width (Preferences › Sketch, mitcad#4536).
  m_projectedWidth = savedProjectedLineWidth();
  m_highlightRatio = devicePixelRatioF() > 0.0 ? devicePixelRatioF() : 1.0;
  setHoverColor(savedHoverColor()); // Preferences › Display › Hover color (mitcad#3270)
  setOwnSelectionStyle();
  logSelectionLook();
  m_grid = new LayoutGrid();
  m_grid->SetZLayer(m_gridLayer);
  setGridColors(*m_grid, m_paper);

  // In glass of its own (mitcad#430).
  m_orientationCube = makeViewCube();
  // In its layer with its own lights (mitcad#5368), its hover too (the
  // hover's presentation takes the hover style's layer).
  m_orientationCube->SetZLayer(m_cubeLayer);
  m_orientationCube->DynamicHilightAttributes()->SetZLayer(m_cubeLayer);
  m_orientationCube->SetViewAnimation(ViewAnimation());
  m_orientationCube->SetFixedAnimationLoop(false);
  m_orientationCube->SetAutoStartAnimation(true);
  // A click's turn framed as the view's own turns are (mitcad#2684): into
  // the free area, or at the view's zoom with Keep zoom on cube turns and
  // face views (a face, an edge or a corner, mitcad#3096).
  setViewCubeFit(*m_orientationCube, [this](const occ::handle<Graphic3d_Camera>& end) { return fitCubeTurn(end); });
  // In the upper right corner, with its labels in capitals.
  m_orientationCube->SetTransformPersistence(
      cubePersistence(1.0, Aspect_TOTP_RIGHT_UPPER, QPoint(cubeOffset(), cubeOffset())));
  m_cubeBaseSize = viewCubeSize(*m_orientationCube); // the nominal size, not the face's (mitcad#1620)
  m_cubeBaseFont = m_orientationCube->FontHeight();
  // The faces' names in the interface language (mitcad#1674), as UTF-8 (the
  // faces' textures read them so, view/ViewCube.cpp), in capitals whatever
  // case the catalogue has (mitcad#4264). Each name has the translator
  // comment of its own (lupdate files a comment on the next text only).
  for (const auto& [side, label] :
       {std::pair{V3d_Yneg,
                  //: A face of the view cube, in capitals; a short word that fits the face.
                  QT_TRANSLATE_NOOP("ViewCube", "FRONT")},
        std::pair{V3d_Ypos,
                  //: A face of the view cube, in capitals; a short word that fits the face.
                  QT_TRANSLATE_NOOP("ViewCube", "BACK")},
        std::pair{V3d_Xneg,
                  //: A face of the view cube, in capitals; a short word that fits the face.
                  QT_TRANSLATE_NOOP("ViewCube", "LEFT")},
        std::pair{V3d_Xpos,
                  //: A face of the view cube, in capitals; a short word that fits the face.
                  QT_TRANSLATE_NOOP("ViewCube", "RIGHT")},
        std::pair{V3d_Zpos,
                  //: A face of the view cube, in capitals; a short word that fits the face.
                  QT_TRANSLATE_NOOP("ViewCube", "TOP")},
        std::pair{V3d_Zneg,
                  //: A face of the view cube, in capitals; a short word that fits the face.
                  QT_TRANSLATE_NOOP("ViewCube", "BOTTOM")}}) {
    const QByteArray shown = viewCubeFaceName(QCoreApplication::translate("ViewCube", label)).toUtf8();
    m_orientationCube->SetBoxSideLabel(side, TCollection_AsciiString(shown.constData()));
  }

  // The next slice of a large selection's highlights (setHighlights,
  // mitcad#1631); UI tests wait for them as for what they log.
  m_highlightTimer = new QTimer(this);
  m_highlightTimer->setSingleShot(true);
  connect(m_highlightTimer, &QTimer::timeout, this, &OcctViewer::drawHighlightSlice);
  TestSync::watch(m_highlightTimer);
  // The picks' search trees ahead of them (startPickTrees, mitcad#5877). UI
  // tests do not wait for it: a click or a search finds what is built so
  // far, as a user's does.
  m_pickTreesTimer = new QTimer(this);
  m_pickTreesTimer->setSingleShot(true);
  connect(m_pickTreesTimer, &QTimer::timeout, this, &OcctViewer::buildPickTreesSlice);
  bool stepSet = false;
  const int step = qEnvironmentVariableIntValue("MITCAD_TEST_HIGHLIGHT_STEP_MS", &stepSet);
  m_highlightStepMs = stepSet && step >= 0 ? step : -1;
  // A wheel zoom glide's frames each counted as this long (mitcad#3487):
  // a UI test's glide takes the same frames on a busy machine.
  m_wheelGlideTestFrameMs = std::max(0, qEnvironmentVariableIntValue("MITCAD_TEST_WHEEL_GLIDE_FRAME_MS"));
  // The glide into a sketch played at this percentage of its speed
  // (mitcad#4293): a UI test's glide lasts long enough on a busy machine to
  // show frames between the views and to take a click on its way.
  const int sketchGlidePercent = qEnvironmentVariableIntValue("MITCAD_TEST_SKETCH_GLIDE_PERCENT");
  m_sketchGlideSpeed = sketchGlidePercent > 0 ? sketchGlidePercent / 100.0 : 1.0;
  m_restTimer = new QTimer(this);
  m_restTimer->setSingleShot(true);
  m_restTimer->setInterval(kRestMilliseconds);
  connect(m_restTimer, &QTimer::timeout, this, &OcctViewer::logCamera);
  TestSync::watch(m_restTimer);
  // A live window resize ends once the view's size rests (mitcad#2967).
  m_liveResizeTimer = new QTimer(this);
  m_liveResizeTimer->setSingleShot(true);
  m_liveResizeTimer->setInterval(kLiveResizeRestMs);
  connect(m_liveResizeTimer, &QTimer::timeout, this, &OcctViewer::endLiveResize);
  TestSync::watch(m_liveResizeTimer);
  m_scrollTimer = new QTimer(this);
  m_scrollTimer->setSingleShot(true);
  m_scrollTimer->setInterval(kScrollEndMilliseconds);
  connect(m_scrollTimer, &QTimer::timeout, this, [this] {
    m_scrollRefused = false; // the refused scroll paused: the next one may pan or orbit
    m_threeFingerSlide = false; // its fingers paused (mitcad#3398): the next step begins again
    endScrollDrag();
  });
  // A Windows precision touchpad's three-finger slide (mitcad#3624): read
  // once for the process, handed to the view under the pointer
  // (routeTouchpadStep); a stub that starts nothing on other platforms.
  if (QGuiApplication::platformName() == QLatin1String("windows")) {
    static bool touchpadStarted = false;
    if (!touchpadStarted) {
      touchpadStarted = true;
      startPrecisionTouchpadInput(&routeTouchpadStep);
    }
  }
  // The application left (Cmd-Tab, another application's window): the
  // releases and the keys' releases go elsewhere, so the view's drag and F4
  // end here, as the AppKit frontend does when its window resigns key
  // (mitcad#1573).
  connect(qGuiApp, &QGuiApplication::applicationStateChanged, this, [this](Qt::ApplicationState state) {
    if (state != Qt::ApplicationActive) {
      deactivated(nullptr);
    }
  });
  m_navigationClock.start();
  // A middle double-click's clicks move no farther than a left click.
  m_middleHome = MiddleHomeClick(kDragPixels);
  m_middleRight = MiddleRightChord(kDragPixels); // a right tap moves no farther than a click (mitcad#3138)
  // Both buttons together start their drag while the first one has moved
  // no farther than a click (mitcad#3864).
  m_leftRight = LeftRightChord(kDragPixels);
  // A mouse gesture is a drag past the click's distance (mitcad#3225).
  m_gesture = MouseGestureTracker(kDragPixels);
  m_navigationTimer = new QTimer(this);
  m_navigationTimer->setSingleShot(true);
  connect(m_navigationTimer, &QTimer::timeout, this, &OcctViewer::updateNavigation);
  TestSync::watch(m_navigationTimer);
  // A capsule of the cube's glass (mitcad#430).
  m_homeButton = new ViewCubeHomeButton(this);
  m_homeButton->setObjectName(QStringLiteral("viewHome"));
  m_homeButton->setIcon(overlayIcon(QStringLiteral("home"), IconBackdrop::Light));
  m_homeButton->setAutoRaise(true);
  // Reached by Tab from the view, the corner's handle after it (mitcad#3453,
  // OcctViewerCubePlace.cpp); a click leaves the keyboard where it is.
  m_homeButton->setFocusPolicy(Qt::TabFocus);
  m_homeButton->setToolTip(tr("Home: the home view of the whole design; right-click to set the current view as Home"));
  connect(m_homeButton, &QToolButton::clicked, this, [this] {
    qDebug() << "View home";
    runViewOperation(QStringLiteral("home"), [this] { goHome(); });
  });
  // A right-click on the house, or the Menu key or Shift+F10 while it has
  // the keyboard, opens the orientation cube's menu with Set Current View
  // as Home (mitcad#4119), as a right-click on the cube does.
  m_homeButton->setMenuRequest([this](const QPoint& global, bool keyboard) {
    qDebug().noquote() << (keyboard ? QStringLiteral("Home button menu: keyboard")
                                    : QStringLiteral("Home button menu: right-click"));
    m_context->ClearDetected(false);
    emit orientationCubeMenuRequested(global);
  });
  // The cube's arrows (P9): triangles to the faces beside the one in
  // sight, curved arrows that roll the view; drawn as icons (see
  // updateOverlayIcons), not as text glyphs, so that they are sharp on any
  // screen and follow the view's background.
  for (const auto& [id, tip] :
       {std::pair{"up", QT_TR_NOOP("Turn to the face above")},
        std::pair{"down", QT_TR_NOOP("Turn to the face below")},
        std::pair{"left", QT_TR_NOOP("Turn to the face on the left")},
        std::pair{"right", QT_TR_NOOP("Turn to the face on the right")},
        std::pair{"cw", QT_TR_NOOP("Roll the view 90 degrees clockwise")},
        std::pair{"ccw", QT_TR_NOOP("Roll the view 90 degrees counter-clockwise")}}) {
    QToolButton* arrow = makeOverlayButton(this);
    const QString name = QString::fromLatin1(id);
    arrow->setObjectName(QStringLiteral("orientationCube_") + name);
    arrow->setIcon(overlayIcon(name, IconBackdrop::Light));
    arrow->setToolTip(tr(tip));
    arrow->setAutoRaise(true);
    arrow->setFocusPolicy(Qt::NoFocus);
    arrow->hide();
    connect(arrow, &QToolButton::clicked, this, [this, name] { pressCubeArrow(name); });
    m_cubeArrows.emplace_back(name, arrow);
  }
  // The corner's place, its handle and its move (mitcad#3347).
  m_cubePlace = savedCubePlace();
  setupCubeMove();
  m_cubeHandle->setIcon(overlayIcon(QStringLiteral("grip"), IconBackdrop::Light));
  // Its Pan and Zoom controls (mitcad#3794).
  setupCubeNavigate();
  m_cubePan->setIcon(overlayIcon(QStringLiteral("pan"), IconBackdrop::Light));
  m_cubeZoom->setIcon(overlayIcon(QStringLiteral("zoom"), IconBackdrop::Light));
  sizeCubeButtons(); // at the cube's size (mitcad#2071)
  applyDevicePixelRatio(); // the ratio of the screen the view starts on

  m_view = m_viewer->CreateView();
  m_view->SetImmediateUpdate(false);
  // The samples before the driver is known (MITCAD_VIEWPORT_AA or four);
  // the view's first attach chooses them again with its driver, before
  // the first frame (applyViewportSamples, mitcad#2874).
  applyViewportSamples(QString(), QString(), false);
  if (timingLogged()) {
    // The time between two presented frames, and (mitcad#5649) how much of
    // it went before the frame's drawing began (the window's thread at
    // other work or waiting for a model's job), into drawing it, and after
    // it until Qt presented it: "Timing frame swap: 1698.28 ms, 1650.10 ms
    // before its drawing began, drawn in 40.08 ms, presented 8.10 ms
    // after".
    connect(this, &QOpenGLWidget::frameSwapped, this, [this, clock = QElapsedTimer(), last = qint64(-1)]() mutable {
      const qint64 now = frameClockNs();
      if (clock.isValid()) {
        QString parts;
        const FrameDrawing drawing = m_frameDrawing;
        if (last >= 0 && drawing.began >= last && drawing.ended >= drawing.began && now >= drawing.ended) {
          parts = QStringLiteral(", %1 ms before its drawing began, drawn in %2 ms, presented %3 ms after")
                      .arg(static_cast<double>(drawing.began - last) / 1.0e6, 0, 'f', 2)
                      .arg(static_cast<double>(drawing.ended - drawing.began) / 1.0e6, 0, 'f', 2)
                      .arg(static_cast<double>(now - drawing.ended) / 1.0e6, 0, 'f', 2);
        }
        qDebug().noquote() << QStringLiteral("Timing frame swap: %1 ms%2")
                                  .arg(static_cast<double>(clock.nsecsElapsed()) / 1.0e6, 0, 'f', 2)
                                  .arg(parts);
      }
      clock.start();
      last = now;
    });
    // Pointer moves to the frame that shows them (mitcad#2997): "Timing
    // pointer to frame: 21.40 ms, drawn after 4.10 ms, 3 move(s)", from the
    // first move no frame drew yet until Qt presented the frame that drew
    // it (paintView hands the moves to that frame).
    new PointerMoveWatch(*this, [this] {
      if (!m_pointerTiming.moved.isValid()) {
        m_pointerTiming.moved.start();
      }
      ++m_pointerTiming.moves;
    });
    connect(this, &QOpenGLWidget::frameSwapped, this, [this] {
      PointerTiming& pointer = m_pointerTiming;
      if (!pointer.drawnSince.isValid()) {
        return;
      }
      qDebug().noquote() << QStringLiteral("Timing pointer to frame: %1 ms, drawn after %2 ms, %3 move(s)")
                                .arg(static_cast<double>(pointer.drawnSince.nsecsElapsed()) / 1.0e6, 0, 'f', 2)
                                .arg(pointer.drawnAfterMs, 0, 'f', 2)
                                .arg(pointer.drawnMoves);
      pointer.drawnSince.invalidate();
    });
  }
  m_view->SetBgGradientColors(Quantity_Color(0.93, 0.94, 0.96, Quantity_TOC_RGB),
                              Quantity_Color(0.74, 0.77, 0.82, Quantity_TOC_RGB),
                              Aspect_GradientFillMethod_Vertical);
  m_view->SetProj(V3d_TypeOfOrientation_Zup_AxoRight);

  bindGestures();
  // The view reports picks and keeps no selection of its own, so every pick
  // replaces OCCT's selection; the owner of the view decides what a pick
  // with Ctrl or Shift does (in sketch mode Ctrl+Shift too, mitcad#217). A
  // click on the orientation cube is a pick of it. A click with Alt is a
  // pick too (mitcad#1713: Flex's node free in space), reported with its
  // keys; an Alt drag stays the navigation's where it binds one.
  auto& schemes = ChangeMouseSelectionSchemes();
  schemes.Clear();
  for (const Aspect_VKeyFlags keys :
       std::initializer_list<Aspect_VKeyFlags>{Aspect_VKeyFlags_NONE, Aspect_VKeyFlags_CTRL, Aspect_VKeyFlags_SHIFT,
                                               kCtrlShift, kCubeDrag, Aspect_VKeyFlags_ALT}) {
    schemes.Bind(Aspect_VKeyMouse_LeftButton | keys, AIS_SelectionScheme_Replace);
  }
  // Object dragging is meant for manipulators, which the view does not have
  // yet. Left unbound it turns a left drag into a view rotation that OCCT 8.0
  // starts without an initial camera state and fails (gp_Dir::Cross).
  SetAllowDragging(false);

  setMouseTracking(true);
  setFocusPolicy(Qt::StrongFocus);
#ifdef Q_OS_MACOS
  if (QGuiApplication::platformName() == QLatin1String("cocoa")) {
    // Qt's Cocoa plugin sends raw touchpad contacts to this widget. Accept
    // the first finger too, so the sequence starts under the pointer.
    setAttribute(Qt::WA_AcceptTouchEvents);
    setAttribute(Qt::WA_TouchPadAcceptSingleTouchEvents);
  }
#endif
  // Tab from the view: the cube's Home button, then its handle, then on to
  // what follows the view (mitcad#3453).
  setTabOrder(this, m_homeButton);
  setTabOrder(m_homeButton, m_cubeHandle);
  setUpdateBehavior(QOpenGLWidget::NoPartialUpdate);
  // Shift widens a selection scope's clicks wherever the keyboard is
  // (eventFilter, mitcad#217).
  if (QCoreApplication::instance() != nullptr) {
    QCoreApplication::instance()->installEventFilter(this);
  }

  setFormat(viewportSurfaceFormat());
  // Told when another view lets go of its context (mitcad#5171).
  liveViews().push_back(this);
}

namespace {

void eraseBrowserDatumHover(occ::handle<Graphic3d_Structure>& structure) {
  if (!structure.IsNull()) {
    // Unregister the overlay from the viewer before releasing its GPU structure.
    structure->Erase();
    structure.Nullify();
  }
}

} // namespace

OcctViewer::~OcctViewer() {
  // No longer told of other views going (mitcad#5171).
  std::vector<OcctViewer*>& views = liveViews();
  views.erase(std::remove(views.begin(), views.end(), this), views.end());
  // ~QOpenGLWidget destroys the context after this part of the view is
  // gone: no reset handling then (mitcad#3319).
  QObject::disconnect(m_glContextWatch);
  // The hand of a cube move left in place (mitcad#3347).
  if (m_cubeCursor >= 0) {
    QGuiApplication::restoreOverrideCursor();
    m_cubeCursor = -1;
  }
  // The pointer a cube drag hid (mitcad#4234).
  if (m_cubeDragHidden) {
    QGuiApplication::restoreOverrideCursor();
    m_cubeDragHidden = false;
  }
  // Keep the X11 display connection alive until Qt's own context is current
  // again; releasing it earlier can crash in ~QOpenGLWidget().
  occ::handle<Aspect_DisplayConnection> display = m_viewer->Driver()->GetDisplayConnection();

#ifdef __APPLE__
  QObject::disconnect(m_renderedContextCleanup);
  releaseRenderedSurfaceContext();
#endif

  if (QCoreApplication::instance() != nullptr) {
    QCoreApplication::instance()->removeEventFilter(this);
  }
  // OCCT's resources go in the context they were made in. Where OCCT
  // draws with Qt's context of this view (EGL on Linux, Windows, macOS),
  // that context is made current through Qt first (mitcad#5171): OCCT's
  // view removal makes its context current behind Qt's back
  // (OpenGl_GraphicDriver::RemoveView), and Qt's count of the current
  // context would otherwise name another view's, or the one Qt composes
  // the window with, while OCCT lets go. The view's own EGL one where Qt
  // runs on GLX (mitcad#2292): ViewGlCurrent switches to it from Qt's.
  const bool attached = m_glAttached && !m_view.IsNull() && !m_view->Window().IsNull();
  // After a graphics reset the view could not recover from (mitcad#5587),
  // Qt's lost context is not made current: no context is, so that OCCT's
  // removal deletes nothing in another context.
  const bool lostContext = m_glLostForGood && viewContextLost();
  if (attached && lostContext) {
    if (QOpenGLContext* current = QOpenGLContext::currentContext()) {
      current->doneCurrent();
    }
  } else if (attached) {
    makeCurrent();
  }
  QString releasedIn = attached ? QStringLiteral("in its own context") : QStringLiteral("(never drawn)");
  if (attached && lostContext) {
    releasedIn = QStringLiteral("without its context, lost in a graphics reset");
  }
  {
    const ViewGlCurrent current(*this);
#ifdef MITCAD_OCCT_EGL
    if (m_viewEgl != nullptr && m_viewEgl->context != nullptr && m_viewEgl->context->isCurrent() && m_glAttached &&
        !m_viewEgl->framebuffer.IsNull()) {
      m_viewEgl->framebuffer->Release(glContextOf(m_view).get());
    }
#endif
    if (attached) {
#ifdef MITCAD_OCCT_EGL
      const occ::handle<OpenGl_Context> gl = glContextOf(m_view);
      const bool own = !gl.IsNull() && static_cast<const void*>(eglGetCurrentContext()) ==
                                           static_cast<const void*>(gl->RenderingContext());
#else
      const bool own = QOpenGLContext::currentContext() == context();
#endif
      if (!own && !lostContext) {
        releasedIn = QStringLiteral("with another OpenGL context current (the view's could not be made current)");
      }
    }
    eraseBrowserDatumHover(m_browserDatumStructure);
    if (m_sketchBatches) {
      m_sketchBatches->release(); // its objects go with the rest below
    }
    m_context->RemoveFilters();
    m_context->RemoveAll(false);
    m_context.Nullify();
    m_view->Remove();
    m_view.Nullify();
    m_viewer.Nullify();
  }
  // Said for each view that goes (mitcad#5171): a report's log shows which
  // view a later broken frame followed.
  qInfo().noquote() << QStringLiteral("3D view %1: closed after %2 frames, its OpenGL resources let go %3")
                           .arg(m_viewNumber)
                           .arg(m_framesDrawn)
                           .arg(releasedIn);

  if (!lostContext) {
    makeCurrent();
  }
#ifdef MITCAD_OCCT_EGL
  // The painted frame's texture in Qt's paint engine goes with Qt's
  // context current (mitcad#3343), not later with the view's members.
  if (m_viewEgl != nullptr) {
    m_viewEgl->frame = QImage();
  }
#endif
  display.Nullify();
  // ~QOpenGLWidget destroys the context next: the other views are drawn
  // in full and checked at their next frame (mitcad#5171).
  if (attached) {
    tellOtherViewsGone();
  }
}

// ---------------------------------------------------------------------------
// Scene

// OCCT 8.0 quirk: an object displayed without a selection mode (-1) and
// activated later with Activate() is never picked. Pickable objects are
// therefore displayed with a selection mode, and modes are switched with
// SetSelectionModeActive(..., Multiple), which keeps them pickable.
void OcctViewer::display(const occ::handle<AIS_Shape>& object, int displayMode, PickInfo info,
                         bool pickable) {
  // The design's origin at a size on the screen (mitcad#1748): its shape
  // in device pixels, scaled about the origin to the zoom of each frame;
  // its picks follow the same transform in OCCT's selector. It is drawn in
  // depth with the model: a body in front of it hides it, and the picks'
  // rules for planes (behind the bodies in Create Sketch, mitcad#844; last
  // in a placement input, mitcad#656) hold as for any plane.
  if (m_originOnScreen && isOriginItem(info.item)) {
    object->SetTransformPersistence(new Graphic3d_TransformPers(Graphic3d_TMF_ZoomPers, gp::Origin()));
  } else if (const std::optional<gp_Pnt> anchor = screenDatumAnchor(info.item)) {
    // A construction plane or axis kept at a size on the screen
    // (mitcad#4634), and its highlights: scaled about where it is drawn,
    // in depth with the model as the origin's.
    object->SetTransformPersistence(new Graphic3d_TransformPers(Graphic3d_TMF_ZoomPers, *anchor));
  }
  if (!pickable) {
    m_context->Display(object, displayMode, -1, false);
    return;
  }
  const int selectionMode = info.body
      ? AIS_Shape::SelectionMode(info.highlight && info.item.kind == SelectKind::Edge ? TopAbs_EDGE : TopAbs_FACE)
      : 0;
  m_pickInfo[object.get()] = std::move(info);
  m_context->Display(object, displayMode, selectionMode, false);
  m_pickTreesWanted = true; // from the next frame on (startPickTrees)
  activatePicking(object); // the display's mode kept when it is the one wanted (mitcad#5335)
}

void OcctViewer::remove(const occ::handle<AIS_Shape>& object) {
  m_pickInfo.erase(object.get());
  m_inactiveObjects.erase(object.get());
  m_unfilledProfiles.erase(object.get());
  m_context->Remove(object, false);
}

void OcctViewer::activatePicking(const occ::handle<AIS_Shape>& object) {
  const auto info = m_pickInfo.find(object.get());
  if (info == m_pickInfo.end()) {
    return;
  }
  // The modes wanted with their pick widths, found first (mitcad#5335):
  // a displayed object whose active modes are already the ones wanted
  // keeps them, not deactivated and activated again (each display did it
  // twice, each filter's change once, for each entity of a dense drawing).
  // Any other case deactivates every mode first, as before.
  std::vector<std::pair<int, int>> wanted;
  bool entityModes = false; // the non-body branch: its picks' priorities below
  bool outline = false;
  const auto activate = [&wanted](int mode, int sensitivity) { wanted.emplace_back(mode, sensitivity); };
  // A highlight on a ghost lets a click through to what lies behind
  // (mitcad#147); its item is deselected in the panel.
  const bool ghostHighlight = info->second.highlight && isGhosted(info->second.item.occurrence);
  const SelectFilter kinds = ghostHighlight ? SelectFilter() : activeKinds();
  const int edgeSensitivity = m_edgesFirst ? kOutlineEdgeSensitivity : kEdgeSensitivity;
  if (ghostHighlight) {
    // No mode: every mode deactivated below.
  } else if (info->second.body) {
    // A body whose shape is a lone face (a mesh body, a single sewn
    // strip), edge or vertex: its whole-body owner covers the same place
    // as that face's, edge's or vertex's. An input that takes that kind
    // too picks it as before (the body's face for Fit Surface); one that
    // takes only bodies picks the body (Thicken, mitcad#2544).
    const TopAbs_ShapeEnum whole = object->Shape().IsNull() ? TopAbs_SHAPE : object->Shape().ShapeType();
    const bool sameAsPart = (whole == TopAbs_FACE && kinds.testFlag(SelectKind::Face)) ||
                            (whole == TopAbs_EDGE && kinds.testFlag(SelectKind::Edge)) ||
                            (whole == TopAbs_VERTEX && kinds.testFlag(SelectKind::Vertex));
    if (kinds.testFlag(SelectKind::Body) && !sameAsPart) {
      activate(0, kFaceSensitivity);
    }
    if (kinds.testFlag(SelectKind::Face)) {
      activate(AIS_Shape::SelectionMode(TopAbs_FACE), kFaceSensitivity);
    }
    if (kinds.testFlag(SelectKind::Edge)) {
      activate(AIS_Shape::SelectionMode(TopAbs_EDGE), edgeSensitivity);
    }
    if (kinds.testFlag(SelectKind::Vertex)) {
      activate(AIS_Shape::SelectionMode(TopAbs_VERTEX), kVertexSensitivity);
    }
  } else if (info->second.highlight || kinds.testFlag(info->second.item.kind)) {
    // Highlights stay pickable, so a click on a selected item deselects it;
    // the filter decides whether the active input takes it. Curves and
    // points (sketch geometry, axes) are as wide as a body's edges and
    // vertices, which may lie under them.
    int sensitivity = kFaceSensitivity;
    if (!object->Shape().IsNull()) {
      switch (object->Shape().ShapeType()) {
      case TopAbs_VERTEX:
        sensitivity = kVertexSensitivity;
        break;
      case TopAbs_EDGE:
      case TopAbs_WIRE:
        sensitivity = edgeSensitivity;
        break;
      case TopAbs_COMPOUND:
        // A text's outline: edges only.
        outline = !TopExp_Explorer(object->Shape(), TopAbs_FACE).More() &&
                  TopExp_Explorer(object->Shape(), TopAbs_EDGE).More();
        sensitivity = outline ? kEdgeSensitivity : kFaceSensitivity;
        break;
      default:
        break;
      }
    }
    activate(0, sensitivity);
    entityModes = true;
  }
  // The modes kept when a displayed object has exactly the ones wanted
  // active, in the context and in its selector (mitcad#5335): a filter's
  // change (sketch mode sets one as it opens and again with its refresh)
  // deactivated and activated again each of a dense drawing's 50 192
  // entities, which kept their one mode.
  bool kept = false;
  if (object->DisplayStatus() == PrsMgr_DisplayStatus_Displayed) {
    NCollection_List<int> active;
    m_context->ActivatedModes(object, active);
    kept = static_cast<std::size_t>(active.Size()) == wanted.size();
    for (const std::pair<int, int>& entry : wanted) {
      bool on = false;
      for (NCollection_List<int>::Iterator it(active); it.More() && !on; it.Next()) {
        on = it.Value() == entry.first;
      }
      kept = kept && on && m_context->SelectionManager()->IsActivated(object, entry.first);
    }
  }
  if (!kept) {
    m_context->Deactivate(object);
    m_pickTreesWanted = m_pickTreesWanted || !wanted.empty(); // startPickTrees
  }
  // Pick widths in device pixels (PickContext.hpp): edges and vertices
  // wider than faces.
  const qreal ratio = devicePixelRatioF();
  for (const auto& [mode, sensitivity] : wanted) {
    if (!kept) {
      m_context->SetSelectionModeActive(object, mode, true, AIS_SelectionModesConcurrency_Multiple);
    }
    const int pixels = qRound(sensitivity * ratio);
    const occ::handle<SelectMgr_Selection>& selection = object->Selection(mode);
    if (!selection.IsNull() && selection->Sensitivity() != pixels) {
      m_context->SetSelectionSensitivity(object, mode, pixels);
    }
  }
  if (entityModes) {
    // A construction curve ranks after an ordinary curve at the same depth:
    // a 3D sketch's fillet keeps a construction line to its corner over the
    // trimmed line (mitcad#1548), and a click on the line drawn solid picks
    // that line, not the dashed one under it. Alone under the cursor, the
    // construction curve is picked as before.
    const auto look = m_sketchEntityLooks.find(object.get());
    if (look != m_sketchEntityLooks.end() && look->second.construction && !look->second.point &&
        !object->Shape().IsNull()) {
      const occ::handle<SelectMgr_Selection>& selection = object->Selection(0);
      const TopExp_Explorer edge(object->Shape(), TopAbs_EDGE);
      if (!selection.IsNull() && edge.More()) {
        const int priority = StdSelect_BRepSelectionTool::GetStandardPriority(edge.Current(), TopAbs_SHAPE) - 1;
        for (const occ::handle<SelectMgr_SensitiveEntity>& entity : selection->Entities()) {
          entity->BaseSensitive()->OwnerId()->SetPriority(priority);
        }
      }
    }
    if (outline) {
      // OCCT ranks a compound after the edges at the same depth, so a curve
      // within its width beside a text (the text's frame) won over the text
      // under the cursor. The outline ranks as an edge: the nearer is picked.
      const occ::handle<SelectMgr_Selection>& selection = object->Selection(0);
      if (!selection.IsNull()) {
        const TopExp_Explorer edge(object->Shape(), TopAbs_EDGE);
        const int priority = StdSelect_BRepSelectionTool::GetStandardPriority(edge.Current(), TopAbs_SHAPE);
        for (const occ::handle<SelectMgr_SensitiveEntity>& entity : selection->Entities()) {
          entity->BaseSensitive()->OwnerId()->SetPriority(priority);
        }
      }
    }
  }
}

void OcctViewer::setEdgesFirst(bool on) {
  if (m_edgesFirst == on) {
    return;
  }
  m_edgesFirst = on;
  // The hover's edges at the outline picks' width, or back (AF3b P4).
  applyHoverColor(m_hoverColor);
  qDebug().noquote() << QStringLiteral("View edges first: %1 (hover edges %2 px)")
                            .arg(on ? QStringLiteral("on") : QStringLiteral("off"))
                            .arg(hoverEdgeWidth());
}

void OcctViewer::activateAllPicking() {
  // With MITCAD_LOG_TIMING (mitcad#5335): each of a dense drawing's
  // entities goes through here at each filter's change.
  ScopedTiming timing("activate picking");
  for (const auto& [uid, body] : m_bodies) {
    activatePicking(body.object);
  }
  for (const auto& [key, profile] : m_profiles) {
    activatePicking(profile);
  }
  for (const auto* objects : {&m_datums, &m_highlights}) {
    for (const occ::handle<AIS_Shape>& object : *objects) {
      activatePicking(object);
    }
  }
  // The sketch entities (mitcad#5392): each one's picks depend only on
  // whether the kinds taken now include sketch curves and sketch points,
  // and on the pixel ratio. Each display gives a new entity what it wants
  // then, and the kinds change only here (setPickFilter, setPickScope,
  // Shift in a scope, a context menu's widened pick, another screen): with
  // the same kinds and ratio as this pass's last time, every entity
  // already has the picks it wants. A dense drawing's 50 192 entities went
  // through here at each selection, timeline hover and refresh, some
  // 90 ms each time, five times on the way into sketch mode. Those whose
  // picks carry a priority of their own still go through: a construction
  // curve's and a text outline's, which OCCT computes anew (without it)
  // when their object is redisplayed.
  const SelectFilter kinds = activeKinds();
  const EntityPicks picks{kinds.testFlag(SelectKind::SketchCurve), kinds.testFlag(SelectKind::SketchPoint),
                          devicePixelRatioF()};
  const bool same = m_entityPicks && *m_entityPicks == picks;
  m_entityPicks = picks;
  std::size_t passed = 0;
  if (same && m_sketchOwnPriorityKnown) {
    // Those with a priority of their own, found by an earlier pass over
    // the same entities (mitcad#5495).
    for (const occ::handle<AIS_Shape>& object : m_sketchOwnPriority) {
      activatePicking(object);
      ++passed;
    }
  } else {
    m_sketchOwnPriority.clear();
    for (const occ::handle<AIS_Shape>& object : m_sketchEntities) {
      const bool own = ownPickPriority(object);
      if (own) {
        m_sketchOwnPriority.push_back(object);
      }
      if (same && !own) {
        continue;
      }
      activatePicking(object);
      ++passed;
    }
    m_sketchOwnPriorityKnown = true;
  }
  timing.setDetail(QStringLiteral("%1 sketch entities, %2 gone through")
                       .arg(static_cast<qulonglong>(m_sketchEntities.size()))
                       .arg(static_cast<qulonglong>(passed)));
}

bool OcctViewer::ownPickPriority(const occ::handle<AIS_Shape>& object) const {
  // As activatePicking gives them: a construction curve ranks after an
  // ordinary curve, a text's outline as an edge.
  if (object.IsNull()) {
    return false;
  }
  if (!object->Shape().IsNull() && object->Shape().ShapeType() == TopAbs_COMPOUND) {
    return true;
  }
  const auto look = m_sketchEntityLooks.find(object.get());
  return look != m_sketchEntityLooks.end() && look->second.construction && !look->second.point;
}

void OcctViewer::setBodies(const std::vector<BodyDisplay>& bodies, BodiesUpdate update) {
  if (m_drawingBodyList) {
    // Given while the event loop turned inside the list being drawn (an
    // open, mitcad#5372): drawn right after it, the latest list only.
    m_bodiesWaiting.emplace(bodies, update);
    return;
  }
  if (m_playbackPoses > 0) {
    update = BodiesUpdate::PlaybackPose; // a panel set aside while its Animate plays (mitcad#3568)
  }
  closePickList(QStringLiteral("bodies changed")); // its items may be gone (mitcad#1703)
  ScopedTiming timing("display");
  int shown = 0;
  // Bodies kept as they are drawn whose other parameters changed (what the
  // rendered view shows, mitcad#46).
  int restyled = 0;
  // Bodies kept as they are drawn, only placed elsewhere (mitcad#838).
  int placed = 0;
  // A design's first bodies coming into an empty view are fitted into it
  // (a design opened, a new design's first body), but not the new bodies a
  // command previews: the view would move under the items still to be
  // picked (mitcad#467). The body the command then makes replaces its
  // preview, so the view stays as the user had it. Once per design
  // (FirstBodiesFit): bodies shown again after the user hid every one stay
  // where the view has them.
  const auto designBodies = [](const std::map<std::string, BodyEntry>& entries) {
    return std::any_of(entries.begin(), entries.end(),
                       [](const auto& entry) { return entry.second.style != BodyDisplay::Style::New; });
  };
  const bool wasEmpty = m_bodies.empty();
  // Bodies shown again from the objects they had when set aside
  // (mitcad#5397).
  int restored = 0;
  QStringList restoredKeys;
  std::map<std::string, BodyEntry> kept;
  // The loop may turn after each body (BusyTurns::turnIfDue, an open's,
  // mitcad#5372): a list given meanwhile waits for this one's end.
  m_drawingBodyList = true;
  auto listEnds = qScopeGuard([this] { m_drawingBodyList = false; });
  // A nested copy (mitcad#3698) beside the body itself: a key of its own.
  const auto ownKey = [](const BodyDisplay& body) {
    return (body.occurrence.empty() ? body.uid : body.uid + "@" + body.occurrence) +
           (body.nestCopy.empty() ? std::string() : "#" + body.nestCopy);
  };
  // A command's preview of a body it changes where it is (a frame's
  // profiles edited, mitcad#5579) comes with the design's own body of the
  // same key: the preview gets a key of its own, so both are kept and the
  // preview's objects go with it (mitcad#5893: before, the preview was
  // drawn but not kept, and stayed drawn after the command).
  std::unordered_set<std::string> designKeys;
  for (const BodyDisplay& body : bodies) {
    if (body.shape && body.style != BodyDisplay::Style::New) {
      designKeys.insert(ownKey(body));
    }
  }
  for (const BodyDisplay& body : bodies) {
    BusyTurns::turnIfDue();
    if (!body.shape) {
      continue;
    }
    std::string key = ownKey(body);
    if (body.style == BodyDisplay::Style::New && designKeys.count(key) > 0) {
      key += "#preview";
    }
    // A placed body is the body's own shape with the occurrence's
    // transformation on the object, so that picks find its named faces.
    const TopoDS_Shape& shape = body.shape->occt();
    // A normal body of an occurrence a command picks through: a ghost.
    const bool ghosted =
        body.style == BodyDisplay::Style::Normal && isGhosted(QString::fromStdString(body.occurrence));
    const BodyDisplay::Style style = ghosted ? BodyDisplay::Style::Ghost : body.style;
    // Outside the active component: drawn as a ghost that stays pickable.
    const bool inactive = isInactive(QString::fromStdString(body.occurrence));
    // Drawn from the same shape in the same look: its objects can show it,
    // placed where it is now.
    const auto drawnAlike = [&](const BodyEntry& drawn) {
      return drawn.style == style && drawn.inactive == inactive && drawn.transparent == body.transparent &&
             !drawn.object.IsNull() && drawn.object->Shape().IsEqual(shape) && drawn.component == body.component &&
             drawn.componentColor == body.componentColor && drawn.color == body.color &&
             viewTextureKey(drawn.appearance) == viewTextureKey(body.appearance) &&
             drawn.sectioned == body.sectioned && drawn.tone == body.tone && drawn.fade == body.fade &&
             sameFaceColors(drawn.faceLooks, body.faceLooks) && drawn.grain == body.grain &&
             drawn.sketchBackdrop == body.sketchBackdrop;
    };
    auto existing = m_bodies.find(key);
    if (existing != m_bodies.end() && drawnAlike(existing->second) &&
        sameTransformation(existing->second.placement.Transformation(), body.placement.Transformation())) {
      BodyEntry entry = existing->second;
      entry.shape = body.shape; // the same geometry may come with new names
      entry.ghosted = ghosted;
      if (!entry.appearance.sameLook(body.appearance) || !sameFaceLooks(entry.faceLooks, body.faceLooks)) {
        ++restyled;
      }
      entry.appearance = body.appearance;
      entry.faceLooks = body.faceLooks;
      const auto info = m_pickInfo.find(entry.object.get());
      if (info != m_pickInfo.end()) {
        info->second.body = body.shape;
      }
      m_bodies.erase(existing);
      kept.emplace(key, entry);
      continue;
    }
    if (existing != m_bodies.end() && drawnAlike(existing->second)) {
      // Only placed elsewhere (a component moved, a Move's drag, mitcad#838):
      // its objects move, nothing is drawn anew from its faces.
      BodyEntry entry = existing->second;
      entry.shape = body.shape;
      entry.ghosted = ghosted;
      if (!entry.appearance.sameLook(body.appearance) || !sameFaceLooks(entry.faceLooks, body.faceLooks)) {
        ++restyled;
      }
      entry.appearance = body.appearance;
      entry.faceLooks = body.faceLooks;
      const auto info = m_pickInfo.find(entry.object.get());
      if (info != m_pickInfo.end()) {
        info->second.body = body.shape;
      }
      placeBody(entry, body.placement);
      ++placed;
      m_bodies.erase(existing);
      kept.emplace(key, entry);
      continue;
    }
    if (existing != m_bodies.end()) {
      parkOrRemoveBody(key, existing->second);
      m_bodies.erase(existing);
    }
    // The same shape set aside in the same look (mitcad#5397): shown again
    // from its objects, placed where it is now.
    const auto parked = std::find_if(m_parkedBodies.begin(), m_parkedBodies.end(), [&](const ParkedBody& candidate) {
      return candidate.key == key && drawnAlike(candidate.entry) && candidate.look == parkedLook(candidate.entry) &&
             instanceLook(candidate.entry).empty();
    });
    if (parked != m_parkedBodies.end()) {
      BodyEntry entry = std::move(parked->entry);
      m_parkedBodies.erase(parked);
      entry.shape = body.shape; // the same geometry may come with new names
      entry.ghosted = ghosted;
      entry.appearance = body.appearance;
      entry.faceLooks = body.faceLooks;
      unparkBody(entry);
      if (!sameTransformation(entry.placement.Transformation(), body.placement.Transformation())) {
        placeBody(entry, body.placement);
      }
      ++restored;
      restoredKeys << QString::fromStdString(key);
      kept.emplace(key, entry);
      continue;
    }
    logParkedMisses(key, body, style, inactive);
    BodyEntry entry;
    entry.uid = body.uid;
    entry.component = body.component;
    entry.componentColor = body.componentColor;
    entry.occurrence = body.occurrence;
    entry.shape = body.shape;
    entry.style = style;
    entry.ghosted = ghosted;
    entry.inactive = inactive;
    entry.transparent = body.transparent;
    entry.placement = body.placement;
    entry.color = body.color;
    entry.appearance = body.appearance;
    entry.faceLooks = body.faceLooks;
    entry.grain = body.grain;
    entry.sectioned = body.sectioned;
    entry.tone = body.tone;
    entry.fade = body.fade;
    entry.nestCopy = body.nestCopy;
    entry.sketchBackdrop = body.sketchBackdrop; // mitcad#3839
    showBody(entry);
    ++shown;
    kept.emplace(key, entry);
  }
  QString detail = QStringLiteral("%1 bodies, %2 new").arg(bodies.size()).arg(shown);
  if (placed > 0) {
    detail += QStringLiteral(", %1 placed").arg(placed);
  }
  if (restored > 0) {
    detail += QStringLiteral(", %1 shown again as set aside").arg(restored);
  }
  timing.setDetail(detail);
  for (auto& [key, entry] : m_bodies) {
    parkOrRemoveBody(key, entry);
  }
  const bool changed = shown > 0 || restyled > 0 || placed > 0 || restored > 0 || !m_bodies.empty();
  m_bodies = std::move(kept);
  listEnds.dismiss();
  m_drawingBodyList = false;
  if (m_bodiesWaiting) {
    // The list given while the loop turned (mitcad#5372), drawn now over
    // this one; what follows here reads the bodies as that left them.
    const std::pair<std::vector<BodyDisplay>, BodiesUpdate> waiting = std::move(*m_bodiesWaiting);
    m_bodiesWaiting.reset();
    setBodies(waiting.first, waiting.second);
  }
  showInstancedCopies(); // the copies drawn instanced (mitcad#3742)
  if (changed) {
    ++m_bodyChanges;
  }
  trimParkedBodies();
  if (restored > 0) {
    // For the UI tests (mitcad#5397): which bodies came back without being
    // drawn anew.
    qDebug().noquote() << QStringLiteral("View bodies shown again as set aside: %1")
                              .arg(restoredKeys.join(QStringLiteral(", ")));
  }
  logBodyEdges();        // Body edge color and width (mitcad#3839)
  if (m_firstFit.shown(wasEmpty, designBodies(m_bodies))) {
    m_fitPending = true;
    m_framingNewDesign = false; // the bodies, not the origin
  }
  // The transparent bodies for the pick order (mitcad#1093).
  m_transparentBodies.clear();
  for (const auto& [key, entry] : m_bodies) {
    if (entry.transparent && entry.style == BodyDisplay::Style::Normal) {
      m_transparentBodies.insert(key);
    }
  }
  logInactiveGhosts();
  logTransparent();
  logFaded();
  sceneChanged();
  if (changed) {
    if (update == BodiesUpdate::Design) {
      // The design changed: View › Turntable's axis was the old bodies'
      // (mitcad#3249).
      stopTurntable(QStringLiteral("the shown bodies changed"));
    } else if (m_turntable && !m_turntable->posed) {
      // A playback's pose, or the pose shown again after it: the camera
      // turns on about its axis, independent of the playback (mitcad#3568).
      m_turntable->posed = true;
      qInfo().noquote() << QStringLiteral("View turntable: turns on while a playback poses the bodies, at %1 deg")
                               .arg(QString::number(m_turntable->angle, 'f', 1));
    }
    emit bodiesChanged();
  }
}

bool OcctViewer::isTransparentPick(const SelectionItem& item) const {
  if (m_transparentBodies.empty()) {
    return false;
  }
  if (item.kind != SelectKind::Body && item.kind != SelectKind::Face && item.kind != SelectKind::Edge &&
      item.kind != SelectKind::Vertex) {
    return false;
  }
  // Keyed as setBodies keys the bodies.
  const std::string uid = item.owner.toStdString();
  const std::string key = item.occurrence.isEmpty() ? uid : uid + "@" + item.occurrence.toStdString();
  return m_transparentBodies.count(key) != 0;
}

void OcctViewer::logTransparent() {
  const int count = static_cast<int>(m_transparentBodies.size());
  const QString line = count == 0 ? QStringLiteral("none")
                                  : QStringLiteral("%1 %2").arg(count).arg(count == 1 ? QStringLiteral("body")
                                                                                      : QStringLiteral("bodies"));
  if (line != m_loggedTransparent) {
    m_loggedTransparent = line;
    qDebug().noquote() << QStringLiteral("View transparent: %1").arg(line);
  }
  // The same bodies by their keys on a line of their own, "F1.b0" in the
  // root and "F4.b0@O1" where an occurrence places it, so that a group's Set
  // All to Transparent can be told from a body's own (mitcad#3286); the
  // first 50 of a large design's. The count's line above stays as the UI
  // tests read it.
  QStringList keys;
  for (const std::string& key : m_transparentBodies) {
    if (keys.size() == 50) {
      keys << QStringLiteral("...");
      break;
    }
    keys << QString::fromStdString(key);
  }
  const QString keyLine = keys.isEmpty() ? QStringLiteral("none") : keys.join(QStringLiteral(", "));
  if (keyLine != m_loggedTransparentKeys) {
    m_loggedTransparentKeys = keyLine;
    qDebug().noquote() << QStringLiteral("View transparent bodies: %1").arg(keyLine);
  }
  logSeeThrough();
}

bool OcctViewer::drawnSeeThrough(const BodyEntry& entry) const {
  return entry.transparent && entry.style == BodyDisplay::Style::Normal && !entry.inactive &&
         shadedFaces(m_visualStyle);
}

void OcctViewer::logSeeThrough() {
  // The levels as the presentations have them, so that the line tells what
  // is drawn, not only what was asked for.
  int count = 0;
  QStringList levels;
  for (const auto& [key, entry] : m_bodies) {
    if (!drawnSeeThrough(entry) || entry.object.IsNull()) {
      continue;
    }
    ++count;
    const QString level = QStringLiteral("%1%").arg(qRound(entry.object->Transparency() * 100.0));
    if (!levels.contains(level)) {
      levels << level;
    }
  }
  const QString line = count == 0 ? QStringLiteral("none")
                                  : QStringLiteral("%1 %2 at %3")
                                        .arg(count)
                                        .arg(count == 1 ? QStringLiteral("body") : QStringLiteral("bodies"))
                                        .arg(levels.join(QStringLiteral(", ")));
  if (line != m_loggedSeeThrough) {
    m_loggedSeeThrough = line;
    qDebug().noquote() << QStringLiteral("View transparent faces: %1").arg(line);
  }
  logTranslucent();
}

bool OcctViewer::drawnTranslucent(const BodyEntry& entry) const {
  return m_visualStyle == VisualStyle::Translucent && entry.style == BodyDisplay::Style::Normal &&
         !entry.inactive;
}

void OcctViewer::logTranslucent() {
  // The levels as the presentations have them, lowest first: the style's
  // own, and a transparent or faded body's where it is more see-through.
  int count = 0;
  std::set<int> levels;
  for (const auto& [key, entry] : m_bodies) {
    if (!drawnTranslucent(entry) || entry.object.IsNull()) {
      continue;
    }
    ++count;
    levels.insert(qRound(entry.object->Transparency() * 100.0));
  }
  QStringList shown;
  for (const int level : levels) {
    shown << QStringLiteral("%1%").arg(level);
  }
  const QString line = count == 0 ? QStringLiteral("none")
                                  : QStringLiteral("%1 %2 at %3")
                                        .arg(count)
                                        .arg(count == 1 ? QStringLiteral("body") : QStringLiteral("bodies"))
                                        .arg(shown.join(QStringLiteral(", ")));
  if (line != m_loggedTranslucent) {
    m_loggedTranslucent = line;
    qDebug().noquote() << QStringLiteral("View translucent: %1").arg(line);
  }
}

void OcctViewer::setTransparentLevel(int percent) {
  const double level = std::clamp(percent, 5, 95) / 100.0;
  if (std::abs(level - m_transparentLevel) < 1e-9) {
    return;
  }
  m_transparentLevel = level;
  dropParkedBodies(QStringLiteral("see-through level changed")); // mitcad#5492
  // The bodies drawn see-through, drawn again with it; the others keep
  // their presentations.
  bool redrawn = false;
  for (auto& [key, entry] : m_bodies) {
    if (drawnSeeThrough(entry)) {
      removeBody(entry);
      showBody(entry);
      redrawn = true;
    }
  }
  showInstancedCopies();
  logSeeThrough();
  if (redrawn) {
    sceneChanged();
  }
}

void OcctViewer::setShadedBrightness(int percent) {
  const int level = std::clamp(percent, 40, 100);
  if (level == m_shadedBrightness) {
    return;
  }
  m_shadedBrightness = level;
  // Every light by the same share (applyLights): the faces keep their
  // shading against each other, and the edges, the hover and overlays,
  // which no light changes (unlit, or emitting their colour, flatMaterial),
  // keep theirs. The selection's lit fill dims with the faces
  // (litFillMaterial, mitcad#5422).
  applyLights();
  qDebug().noquote() << QStringLiteral("View shaded brightness: %1%").arg(level);
  sceneChanged();
}

int OcctViewer::shadedBrightness() const { return m_shadedBrightness; }

void OcctViewer::setLighting(const ViewLighting& lighting) {
  const ViewLighting bounded = lighting.bounded();
  if (bounded == m_lighting) {
    return;
  }
  m_lighting = bounded;
  applyLights();
  qDebug().noquote() << QStringLiteral("View lighting: %1").arg(m_lighting.describe());
  sceneChanged();
}

void OcctViewer::applyLights() {
  const double scale = m_shadedBrightness / 100.0;
  // OCCT takes the lights' colours in linear RGB (lightColor converts the
  // chosen sRGB colour and applies the intensity and the brightness).
  const auto occtLight = [](const LinearRgb& color) {
    return Quantity_Color(std::min(color.red, 1.0), std::min(color.green, 1.0), std::min(color.blue, 1.0),
                          Quantity_TOC_RGB);
  };
  const auto apply = [&occtLight, scale](const ViewLighting& lighting, const occ::handle<V3d_Light>& ambient,
                                          const std::array<occ::handle<V3d_Light>, kViewLightCount>& directional) {
    ambient->SetColor(occtLight(lightColor(lighting.ambientColor, lighting.ambientIntensity, scale)));
    // OCCT's materials reflect a quarter of the ambient light
    // (kAmbientReflectance): four times as strong, a body shows the Ambient
    // light's intensity of its color, as the Preview and lightReaching
    // count it (OCCT sums the ambient lights' colors times their
    // intensities).
    ambient->SetIntensity(static_cast<float>(1.0 / kAmbientReflectance));
    for (int i = 0; i < kViewLightCount; ++i) {
      const DirectionalViewLight& chosen = lighting.lights[static_cast<std::size_t>(i)];
      const occ::handle<V3d_Light>& light = directional[static_cast<std::size_t>(i)];
      // A headlight's direction is where its light goes in the camera's
      // frame: away from where it comes from (lightSource).
      const std::array<double, 3> source = lightSource(chosen.horizontal, chosen.vertical);
      light->SetDirection(gp_Dir(-source[0], -source[1], -source[2]));
      light->SetColor(occtLight(lightColor(chosen.color, chosen.intensity, scale)));
      // Off: kept in the view without effect, so that turning it on again
      // needs no new light.
      light->SetEnabled(chosen.on && chosen.intensity > 0);
    }
  };
  apply(m_lighting, m_ambientLight, m_directionalLights);
  // The orientation cube always as by the default lights, dimmed by
  // Brightness in Dark as the bodies are (mitcad#5368); its layer's light
  // set takes the change at the next frame (OCCT reads its revision).
  apply(ViewLighting::defaults(), m_cubeAmbientLight, m_cubeDirectionalLights);
  m_viewer->UpdateLights();
  // The selection's lit fill (mitcad#5422, litFillMaterial): no selected
  // face brighter than the fill's colour under these lights. Drawn again
  // with it when it changes (once there is a selection to draw).
  const double brightest = brightestLight(m_lighting, scale);
  const double reflectance = brightest > 1.0 ? 1.0 / brightest : 1.0;
  if (std::abs(reflectance - m_selectionFillReflectance) > 1e-9) {
    m_selectionFillReflectance = reflectance;
    if (!m_context.IsNull()) {
      setOwnSelectionStyle();
      if (!m_shownHighlights.empty()) {
        setHighlights(m_shownHighlights);
      }
    }
  }
}

void OcctViewer::logFaded() {
  int count = 0;
  double fade = 0.0;
  for (const auto& [key, entry] : m_bodies) {
    if (entry.fade > 0.0 && entry.style == BodyDisplay::Style::Normal) {
      ++count;
      fade = entry.fade;
    }
  }
  const QString line = count == 0 ? QStringLiteral("none")
                                  : QStringLiteral("%1 %2 at %3%")
                                        .arg(count)
                                        .arg(count == 1 ? QStringLiteral("body") : QStringLiteral("bodies"))
                                        .arg(qRound(fade * 100.0));
  if (line != m_loggedFaded) {
    m_loggedFaded = line;
    qDebug().noquote() << QStringLiteral("View faded: %1").arg(line);
  }
}

int OcctViewer::previewBodyCount() const {
  return static_cast<int>(std::count_if(m_bodies.begin(), m_bodies.end(), [](const auto& entry) {
    return entry.second.style == BodyDisplay::Style::New;
  }));
}

std::vector<BodyDisplay> OcctViewer::shownBodies() const {
  std::vector<BodyDisplay> bodies;
  for (const auto& [key, entry] : m_bodies) {
    if (entry.style != BodyDisplay::Style::Normal && !entry.ghosted) {
      continue;
    }
    BodyDisplay body;
    body.uid = entry.uid;
    body.component = entry.component;
    body.componentColor = entry.componentColor;
    body.shape = entry.shape;
    body.placement = entry.placement;
    body.occurrence = entry.occurrence;
    body.color = entry.color;
    body.appearance = entry.appearance;
    body.faceLooks = entry.faceLooks;
    body.grain = entry.grain;
    body.transparent = entry.transparent;
    body.sectioned = entry.sectioned;
    body.fade = entry.fade;
    body.nestCopy = entry.nestCopy; // mitcad#3698
    body.sketchBackdrop = entry.sketchBackdrop; // mitcad#3839
    bodies.push_back(body);
  }
  return bodies;
}

bool OcctViewer::isGhosted(const QString& occurrence) const {
  if (occurrence.isEmpty()) {
    return false;
  }
  return std::any_of(m_ghosts.begin(), m_ghosts.end(),
                     [&occurrence](const QString& ghost) { return ghostCovers(ghost, occurrence); });
}

void OcctViewer::setGhosts(const QStringList& occurrences) {
  if (occurrences == m_ghosts) {
    return;
  }
  m_ghosts = occurrences;
  int ghosts = 0;
  for (auto& [key, entry] : m_bodies) {
    const bool ghosted = (entry.style == BodyDisplay::Style::Normal || entry.ghosted) &&
                         isGhosted(QString::fromStdString(entry.occurrence));
    if (ghosted != entry.ghosted) {
      removeBody(entry);
      entry.style = ghosted ? BodyDisplay::Style::Ghost : BodyDisplay::Style::Normal;
      entry.ghosted = ghosted;
      showBody(entry);
    }
    ghosts += ghosted ? 1 : 0;
  }
  showInstancedCopies();
  // The highlights on ghosts let clicks through; the others take them again.
  for (const occ::handle<AIS_Shape>& highlight : m_highlights) {
    activatePicking(highlight);
  }
  m_context->ClearDetected(false);
  QStringList labels;
  for (const QString& ghost : m_ghosts) {
    labels << ghostLabel(ghost);
  }
  qDebug().noquote() << QStringLiteral("View ghosts: %1")
                            .arg(m_ghosts.isEmpty() ? QStringLiteral("none")
                                                    : QStringLiteral("%1 (%2 %3)")
                                                          .arg(labels.join(QStringLiteral(", ")))
                                                          .arg(ghosts)
                                                          .arg(ghosts == 1 ? QStringLiteral("body")
                                                                           : QStringLiteral("bodies")));
  sceneChanged();
}

bool OcctViewer::outsideActive(const QString& occurrence) const {
  if (!m_activeScope.on) {
    return false;
  }
  const auto within = [&occurrence](const QString& scope) {
    return occurrence == scope || occurrence.startsWith(scope + QLatin1Char('/'));
  };
  // Edit in Place (mitcad#2353): only the assembly's occurrences.
  if (!m_activeScope.outside.isEmpty()) {
    return !occurrence.isEmpty() &&
           std::any_of(m_activeScope.outside.begin(), m_activeScope.outside.end(), within);
  }
  // The root's own items (an empty occurrence) are outside every component.
  return std::none_of(m_activeScope.occurrences.begin(), m_activeScope.occurrences.end(),
                      [&within](const QString& active) { return active.isEmpty() || within(active); });
}

bool OcctViewer::outsideActive(const SelectionItem& item) const {
  return outsideActive(item.occurrence) && !m_activeScope.normal.contains(item.owner);
}

bool OcctViewer::ghostsShown() const {
  // Context geometry (mitcad#2353) is faded whatever the setting.
  return m_ghostInactive || !m_activeScope.outside.isEmpty();
}

bool OcctViewer::isInactive(const QString& occurrence) const {
  return ghostsShown() && outsideActive(occurrence);
}

bool OcctViewer::isInactiveItem(const SelectionItem& item) const {
  return ghostsShown() && outsideActive(item);
}

void OcctViewer::setActivePickPriority(bool on) {
  m_activePickPriority = on;
}

bool OcctViewer::markInactive(const occ::handle<AIS_Shape>& object, bool inactive) {
  if (inactive) {
    return m_inactiveObjects.insert(object.get()).second;
  }
  return m_inactiveObjects.erase(object.get()) > 0;
}

void OcctViewer::setActiveScope(const ActiveScope& scope) {
  if (scope == m_activeScope) {
    return;
  }
  m_activeScope = scope;
  applyInactiveGhosts();
}

void OcctViewer::setGhostInactive(bool on) {
  if (on == m_ghostInactive) {
    return;
  }
  m_ghostInactive = on;
  applyInactiveGhosts();
}

void OcctViewer::applyInactiveGhosts(bool faded) {
  for (auto& [key, entry] : m_bodies) {
    const bool inactive = isInactive(QString::fromStdString(entry.occurrence));
    if (inactive == entry.inactive) {
      continue;
    }
    entry.inactive = inactive;
    // A command's ghosts and previews keep their look.
    if (entry.style == BodyDisplay::Style::Normal) {
      removeBody(entry);
      showBody(entry);
    }
  }
  showInstancedCopies();
  // Sketch entities, profiles and datums: pale or not, redrawn in place.
  const auto restyle = [this, faded](const occ::handle<AIS_Shape>& object) {
    const auto info = m_pickInfo.find(object.get());
    if (info == m_pickInfo.end()) {
      return false;
    }
    return markInactive(object, isInactiveItem(info->second.item)) || (faded && drawnInactive(object));
  };
  for (const occ::handle<AIS_Shape>& object : m_sketchEntities) {
    const auto look = m_sketchEntityLooks.find(object.get());
    if (look != m_sketchEntityLooks.end() && restyle(object)) {
      styleSketchEntity(object, look->second);
      redisplaySketchEntity(object);
      updateSketchThrough(object, look->second);
    }
  }
  for (const auto& [key, profile] : m_profiles) {
    if (restyle(profile)) {
      styleProfile(profile);
      m_context->Redisplay(profile, false);
      updateProfileThrough(key, profile); // its copy as pale (mitcad#1931)
    }
  }
  for (const occ::handle<AIS_Shape>& datum : m_datums) {
    const auto info = m_pickInfo.find(datum.get());
    if (info != m_pickInfo.end() && restyle(datum)) {
      styleDatum(datum, info->second.item.kind, info->second.item.owner);
      m_context->Redisplay(datum, false);
    }
  }
  updateReadableHovers(); // pale or not, against their colours now (mitcad#3180)
  m_context->ClearDetected(false);
  logInactiveGhosts();
  logSeeThrough(); // an inactive body is drawn as a ghost, not see-through
  sceneChanged();
}

void OcctViewer::logInactiveGhosts() {
  QString line = QStringLiteral("none");
  if (ghostsShown() && m_activeScope.on) {
    // The bodies drawn as ghosts for it: a command's ghosts among them, not
    // its previews.
    const int ghosts = static_cast<int>(std::count_if(m_bodies.begin(), m_bodies.end(), [](const auto& body) {
      const BodyEntry& entry = body.second;
      return entry.inactive && (entry.style == BodyDisplay::Style::Normal || entry.ghosted);
    }));
    line = QStringLiteral("%1 %2 (active %3)")
               .arg(ghosts)
               .arg(ghosts == 1 ? QStringLiteral("body") : QStringLiteral("bodies"))
               .arg(m_activeScope.name);
  }
  if (line != m_loggedInactiveGhosts) {
    m_loggedInactiveGhosts = line;
    qDebug().noquote() << QStringLiteral("View inactive ghosts: %1").arg(line);
  }
}

void OcctViewer::applyRenderedVisibility(BodyEntry& entry) {
  // The bodies stay drawn (their depth hides the overlays behind them); in
  // the rendered mode they are in a layer of their own under the image.
  if (!entry.object.IsNull() && entry.style == BodyDisplay::Style::Normal) {
    const Graphic3d_ZLayerId layer = m_renderedMode ? m_renderedBodyLayer : Graphic3d_ZLayerId_Default;
    if (entry.object->ZLayer() != layer) {
      m_context->SetZLayer(entry.object, layer);
    }
  }
  // Their edges are in layers above the image: hidden under one (shown
  // while a snapshot has it taken out, mitcad#4886).
  const bool visible = !showsRenderedImage() || m_renderedTakenOut;
  for (const occ::handle<AIS_Shape>* object : {&entry.hiddenEdges, &entry.visibleEdges}) {
    if (!object->IsNull()) {
      m_context->SetViewAffinity(*object, m_view, visible);
    }
  }
}

void OcctViewer::setRenderedMode(bool on) {
  if (on == m_renderedMode) {
    return;
  }
  m_renderedMode = on;
  if (!on) {
    setRenderedImage(QImage());
  }
  for (auto& [key, entry] : m_bodies) {
    applyRenderedVisibility(entry);
  }
  updateHoverReveal(); // none in the rendered view (mitcad#5160)
  m_view->Invalidate();
  requestFrame();
}

void OcctViewer::setRenderedImage(const QImage& image, const QString& timingDetail) {
  const bool was = showsRenderedImage();
#ifdef __APPLE__
  m_renderedSurface.reset();
  if (m_renderedSurfaceDisplay) m_renderedSurfaceDisplay->setFrame({}, {}, {}, {}, {});
#endif
  if (image.isNull()) {
    if (!was) {
      return;
    }
    m_renderedImage = QImage();
    m_context->Erase(m_renderedQuad, false);
    m_renderedQuad->setImage({}, 0, 0, {});
    m_renderedTexture.Nullify();
    m_renderedPixels.Nullify();
  } else {
    ScopedTiming prepare("render texture prepare");
    prepare.setDetail(timingDetail);
    // What the image shows: the camera and size of now.
    m_renderedPose = viewPose();
    // OCCT reads the pixels when it draws: the image stays here meanwhile.
    m_renderedImage = image.convertToFormat(QImage::Format_RGB32);
    m_renderedPixels = new Image_PixMap();
    m_renderedPixels->InitWrapper(Image_Format_BGR32, m_renderedImage.bits(),
                                  static_cast<size_t>(m_renderedImage.width()),
                                  static_cast<size_t>(m_renderedImage.height()),
                                  static_cast<size_t>(m_renderedImage.bytesPerLine()));
    m_renderedPixels->SetTopDown(true);
    // A new texture for each frame: OCCT uploads a texture of an aspect
    // once (a new revision of the same one is not uploaded again).
    // Repeated, not clamped: with clamping OCCT samples only its corner.
    m_renderedTexture = new Graphic3d_Texture2D(m_renderedPixels);
    m_renderedTexture->GetParams()->SetFilter(Graphic3d_TOTF_BILINEAR);
    m_renderedTexture->GetParams()->SetModulate(false);
    // The image over the whole view (stretched: a refining frame is
    // smaller), in its layer between the bodies and the overlays.
    int width = 0;
    int height = 0;
    m_view->Window()->Size(width, height);
    if (m_renderedQuad->setImage(m_renderedTexture, width, height, timingDetail) || !was) {
      m_context->Redisplay(m_renderedQuad, false);
    }
    if (!was) {
      m_context->Display(m_renderedQuad, 0, -1, false);
      m_context->SetZLayer(m_renderedQuad, m_renderedImageLayer);
    }
  }
  if (was != showsRenderedImage()) {
    for (auto& [key, entry] : m_bodies) {
      applyRenderedVisibility(entry);
    }
    updateGrid(true);
  }
  m_view->Invalidate();
  requestFrame();
}

#ifdef __APPLE__
void OcctViewer::releaseRenderedSurfaceContext() {
  if (!m_renderedSurfaceDisplay) return;
  // Qt can replace its context when the viewport is reparented. Drop all
  // context-specific resources while the old native context still exists;
  // the retained frame is redrawn lazily in the replacement context.
  makeCurrent();
  const auto previous = glContextOf(m_view);
  m_renderedSurfaceDisplay->release(previous.get());
}

void OcctViewer::setRenderedSurface(std::shared_ptr<render::MacFrameLease> frame, const render::FrameInfo& info,
                                    const QColor& top, const QColor& bottom, const render::Look& look) {
  if (!frame || info.width == 0 || info.height == 0) { setRenderedImage(QImage()); return; }
  const bool was = showsRenderedImage();
  m_renderedPose = viewPose();
  m_renderedImage = QImage();
  m_renderedTexture.Nullify();
  m_renderedPixels.Nullify();
  m_renderedSurface = std::move(frame);
  if (!m_renderedSurfaceDisplay) m_renderedSurfaceDisplay = std::make_shared<render::MacFrameDisplay>();
  m_renderedSurfaceDisplay->setFrame(m_renderedSurface, info, top, bottom, look);
  if (m_renderedQuad->setSurface(m_renderedSurfaceDisplay) || !was) m_context->Redisplay(m_renderedQuad, false);
  if (!was) {
    m_context->Display(m_renderedQuad, 0, -1, false);
    m_context->SetZLayer(m_renderedQuad, m_renderedImageLayer);
    for (auto& [key, entry] : m_bodies) applyRenderedVisibility(entry);
    updateGrid(true);
  }
  m_view->Invalidate();
  requestFrame();
}
#endif

ViewPose OcctViewer::viewPose() const {
  ViewPose pose;
  if (!m_view->Window().IsNull()) {
    m_view->Window()->Size(pose.width, pose.height);
  }
  const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
  const gp_XYZ eye = camera->Eye().XYZ();
  const gp_XYZ center = camera->Center().XYZ();
  const gp_XYZ up = camera->Up().XYZ();
  for (int i = 0; i < 3; ++i) {
    pose.eye[static_cast<std::size_t>(i)] = eye.Coord(i + 1);
    pose.center[static_cast<std::size_t>(i)] = center.Coord(i + 1);
    pose.up[static_cast<std::size_t>(i)] = up.Coord(i + 1);
  }
  pose.scale = camera->Scale();
  pose.orthographic = camera->IsOrthographic();
  return pose;
}

QString OcctViewer::renderedImageStale() const {
  if (!showsRenderedImage() || m_view->Window().IsNull()) {
    return QString();
  }
  // A tolerant comparison (mitcad#216): OCCT's IsEqual with a tolerance of
  // 0 found every camera moved, and the image was dropped on every frame.
  const ViewPose now = viewPose();
  if (now.width != m_renderedPose.width || now.height != m_renderedPose.height) {
    return QStringLiteral("size changed");
  }
  return sameView(now, m_renderedPose) ? QString() : QStringLiteral("camera moved");
}

bool OcctViewer::takeOutRenderedImage(const QSize& size, QString& why) {
  why.clear();
  if (m_renderedTakenOut || !showsRenderedImage() || size.width() <= 0 || size.height() <= 0) {
    return false;
  }
  // The quad fills the picture whatever its size: of the image's camera
  // and of the view's aspect within a hundredth (a snapshot of the view's
  // size times a scale, rounded to pixels), it shows what the bodies would;
  // else the image would be stretched or of another camera.
  why = renderedImageStale();
  if (why.isEmpty()) {
    const ViewPose now = viewPose();
    if (now.width <= 0 || now.height <= 0) {
      why = QStringLiteral("no view size");
    } else {
      const double view = static_cast<double>(now.width) / now.height;
      const double asked = static_cast<double>(size.width()) / size.height();
      if (std::abs(asked / view - 1.0) > 0.01) {
        why = QStringLiteral("aspect %1 of a view of %2")
                  .arg(QString::number(asked, 'f', 3), QString::number(view, 'f', 3));
      }
    }
  }
  if (why.isEmpty()) {
    return false;
  }
  m_renderedTakenOut = true;
  m_context->Erase(m_renderedQuad, false);
  for (auto& [key, entry] : m_bodies) {
    applyRenderedVisibility(entry);
  }
  return true;
}

void OcctViewer::putBackRenderedImage() {
  if (!m_renderedTakenOut) {
    return;
  }
  m_renderedTakenOut = false;
  if (showsRenderedImage()) {
    m_context->Display(m_renderedQuad, 0, -1, false);
    m_context->SetZLayer(m_renderedQuad, m_renderedImageLayer);
  }
  for (auto& [key, entry] : m_bodies) {
    applyRenderedVisibility(entry);
  }
}

void OcctViewer::backgroundColors(QColor& top, QColor& bottom) const {
  top = m_backgroundTop;
  bottom = m_backgroundGradient ? m_backgroundBottom : m_backgroundTop;
}

void OcctViewer::applyBackground() {
  if (m_backgroundGradient) {
    m_view->SetBgGradientColors(occtColor(m_backgroundTop), occtColor(m_backgroundBottom),
                                Aspect_GradientFillMethod_Vertical);
  } else {
    m_view->SetBgGradientStyle(Aspect_GradientFillMethod_None);
    m_view->SetBackgroundColor(occtColor(m_backgroundTop));
  }
}

namespace {

// The least time a body takes to draw for its steps to be logged with
// MITCAD_LOG_TIMING (drawBody, mitcad#5492): a design of many small bodies
// logs none.
constexpr double kBodyStepsLoggedMs = 50.0;

} // namespace

void OcctViewer::showBody(BodyEntry& entry) {
  entry.instanceLook = instanceLook(entry);
  if (!entry.instanceLook.empty()) {
    // One of a set's copies (mitcad#3742): drawn by showInstancedCopies(),
    // once every body of the change is known.
    entry.object.Nullify();
    entry.hiddenEdges.Nullify();
    entry.visibleEdges.Nullify();
    m_instancesPending = true;
    return;
  }
  QElapsedTimer drawing;
  drawing.start();
  drawBody(entry);
  entry.drawMs = static_cast<double>(drawing.nsecsElapsed()) / 1.0e6;
}

void OcctViewer::drawBody(BodyEntry& entry, bool shared) {
  // The bodies set aside stay (mitcad#5492): what changes the view's look
  // drops them itself (dropParkedBodies), and a body drawn anew for its own
  // state (a ghost, an inactive one) leaves theirs as it was.
  m_bodyStencilDirty = true; // its structures named anew (mitcad#5232)
  // Its steps' times, for a body slow to draw (mitcad#5492: a dense
  // design's body took 1 s on the window's thread each time): "Timing body
  // drawn: 1052.10 ms, F2.b0@O1: edge copies 410.20 ms (2310 made, 1844
  // taken), object 2.10 ms, shown 512.00 ms, edge lines 127.80 ms".
  struct DrawSteps {
    QElapsedTimer clock;
    double edges = 0.0;
    double object = 0.0;
    double shown = 0.0;
    std::size_t made = 0;
    std::size_t taken = 0;
    // The copies' own steps where they were made here (mitcad#5649).
    ViewEdges::Steps copies;
    double lap() {
      const double ms = static_cast<double>(clock.nsecsElapsed()) / 1.0e6;
      clock.restart();
      return ms;
    }
  } steps;
  const bool timed = timingLogged();
  QElapsedTimer whole;
  if (timed) {
    steps.clock.start();
    whole.start();
  }
  const auto logSteps = qScopeGuard([&] {
    if (!timed) {
      return;
    }
    const double total = static_cast<double>(whole.nsecsElapsed()) / 1.0e6;
    if (total < kBodyStepsLoggedMs) {
      return;
    }
    // The copies' steps (mitcad#5649): "smooth seams 840.10 ms, walk
    // 12.30 ms, made 20.00 ms, drawn 2.40 ms".
    const QString copySteps = QStringLiteral("smooth seams %1 ms, walk %2 ms, made %3 ms, drawn %4 ms")
                                  .arg(steps.copies.seams, 0, 'f', 2)
                                  .arg(steps.copies.walk, 0, 'f', 2)
                                  .arg(steps.copies.made, 0, 'f', 2)
                                  .arg(steps.copies.drawn, 0, 'f', 2);
    qDebug().noquote() << QStringLiteral("Timing body drawn: %1 ms, %2: edge copies %3 ms (%4 made, %5 taken; %6), "
                                         "object %7 ms, shown %8 ms, edge lines %9 ms")
                              .arg(total, 0, 'f', 2)
                              .arg(QString::fromStdString(entry.occurrence.empty() ? entry.uid
                                                                                   : entry.uid + "@" + entry.occurrence))
                              .arg(steps.edges, 0, 'f', 2)
                              .arg(static_cast<qulonglong>(steps.made))
                              .arg(static_cast<qulonglong>(steps.taken))
                              .arg(copySteps)
                              .arg(steps.object, 0, 'f', 2)
                              .arg(steps.shown, 0, 'f', 2)
                              .arg(steps.lap(), 0, 'f', 2);
  });
  const TopoDS_Shape& shape = entry.shape->occt();
  QColor color = entry.color;
  const bool componentColors = m_componentColors && entry.style != BodyDisplay::Style::New;
  if (componentColors) {
    // The component palette (mitcad#1041): the colour of the component's
    // band in the timeline and of its section caps, so that they agree; the
    // root's bodies the root's section cap colour.
    // The palette in effect (mitcad#3134) by the view's background, as the
    // view's other roles.
    color = entry.componentColor >= 0 ? componentPaletteColor(entry.componentColor, m_backgroundDark) : kCapColor;
  }
  // A normal body outside the active component (mitcad#420) looks like a
  // command's ghost, and stays pickable.
  const bool inactive = entry.inactive && entry.style == BodyDisplay::Style::Normal;
  // A transparent one (mitcad#1093) in the shaded styles: a faint surface
  // in its own colour with its edges, pickable; the wireframe styles draw
  // it as they draw every body.
  // Faded while a 2D sketch is edited (mitcad#3236): drawn as a transparent
  // one, as see-through as Fade bodies says, its edges faded too; picked as
  // usual.
  const bool faded = entry.fade > 0.0 && entry.style == BodyDisplay::Style::Normal && !inactive &&
                     shadedFaces(m_visualStyle);
  const bool seeThrough = drawnSeeThrough(entry) || faded;
  // The Translucent style (mitcad#3256): every other normal body drawn as
  // one outside the active component, pickable as in the other styles; a
  // transparent or faded one keeps its own look, at least as see-through.
  const bool translucent = drawnTranslucent(entry);
  // A normal body's lines from detached copies of its edges, cut finely
  // (mitcad#1633, view/ViewEdges.hpp): its edges in every visual style, and
  // the highlights and the hover of its faces and edges, which take the
  // same copies. Made once for its shape (a style change, a placement or a
  // redraw keeps them); a mesh body's edges stay drawn from its mesh.
  if (entry.style != BodyDisplay::Style::Normal || geometry::body_kind(shape) == geometry::BodyKind::Mesh) {
    entry.edges.reset();
  } else if (!entry.edges || !entry.edges->source().IsSame(shape)) {
    // Another place of the same body (an occurrence, a pattern's copy)
    // shares them, or their copies where it has the shape elsewhere: found
    // by the shape's data (mitcad#4664), not by a walk over every body
    // shown, once for each body drawn.
    const SharedByShape<ViewEdges>::Found found = m_sharedEdges.find(shape);
    std::shared_ptr<const ViewEdges> ready;
    if (!found.same) {
      // Made by the model's job that meshed the body for display
      // (mitcad#5609), or for another view of it.
      ready = ViewEdges::takeForBody(shape);
    }
    if (found.same) {
      entry.edges = found.same;
    } else if (ready) {
      entry.edges = std::move(ready);
      m_sharedEdges.add(entry.edges);
      steps.taken = entry.edges->size();
      // For the UI tests (mitcad#5609): none made here.
      qDebug().noquote() << QStringLiteral("View body %1 edge copies: %2 made by the model's job, none here")
                                .arg(QString::fromStdString(entry.uid))
                                .arg(static_cast<qulonglong>(entry.edges->size()));
    } else {
      std::vector<const ViewEdges*> partners;
      if (found.partner) {
        partners.push_back(found.partner.get());
      }
      // The copies of the edges it shares with the bodies set aside
      // (mitcad#5492): a feature's edit gives the body back rolled back,
      // then its preview, each a new shape that keeps most edges of the
      // one before, which the roll-back and the preview set aside. An edge
      // is the same where its data is (its TShape), so its copy is too.
      for (const ParkedBody& parked : m_parkedBodies) {
        if (parked.entry.edges && parked.entry.edges.get() != found.partner.get()) {
          partners.push_back(parked.entry.edges.get());
        }
      }
      // Its smooth seams (mitcad#1773) by its faces' names too: pieces of
      // one face that a split left. The copies of edges on the curves of
      // the bodies made before (mitcad#5609) taken too.
      entry.edges = ViewEdges::forBody(shape, partners, entry.shape.get());
      m_sharedEdges.add(entry.edges);
      steps.copies = entry.edges->steps();
      steps.made = entry.edges->made();
      steps.taken = entry.edges->size() - std::min(entry.edges->size(), steps.made);
      if (!found.partner && (!partners.empty() || entry.edges->fromBodies() > 0)) {
        // For the UI tests (mitcad#5492): what it took from them, and
        // (mitcad#5609) from the bodies made before by their curves.
        qDebug().noquote() << QStringLiteral("View body %1 edge copies: %2 taken from the bodies set aside, %3 by "
                                             "their curves, %4 made")
                                  .arg(QString::fromStdString(entry.uid))
                                  .arg(static_cast<qulonglong>(steps.taken - entry.edges->fromBodies()))
                                  .arg(static_cast<qulonglong>(entry.edges->fromBodies()))
                                  .arg(static_cast<qulonglong>(steps.made));
      }
    }
  }
  if (timed) {
    steps.edges = steps.lap();
  }
  // A mesh body's display copy with its sharp edges kept (mitcad#2795,
  // view/MeshShading.hpp), in every style: made once for its shape, and
  // shared by its other places.
  if (geometry::body_kind(shape) != geometry::BodyKind::Mesh) {
    entry.meshShading.reset();
  } else if (!entry.meshShading || !entry.meshShading->source().IsSame(shape)) {
    // Found by the shape's data as the edges are (mitcad#4664).
    entry.meshShading = m_sharedMeshShading.find(shape).same;
    if (!entry.meshShading) {
      entry.meshShading = MeshShading::of(shape);
      m_sharedMeshShading.add(entry.meshShading);
      if (entry.meshShading) {
        // For the UI tests: how the mesh is drawn.
        qDebug().noquote() << QStringLiteral("View mesh shading %1: %2 nodes drawn as %3 vertices, %4 triangles, "
                                             "%5 without area left out")
                                  .arg(QString::fromStdString(entry.uid))
                                  .arg(entry.meshShading->nodes())
                                  .arg(entry.meshShading->vertices())
                                  .arg(entry.meshShading->triangles())
                                  .arg(entry.meshShading->leftOut());
      }
    }
  }
  // The component palette shows no textures (mitcad#2186). Each placed
  // body its own part of the images laid along the grain (mitcad#2605), by
  // its key as the render scene names it.
  const std::array<double, 2> grainOffset = render::grainOffset(render::grainKey(entry.uid, entry.occurrence));
  // Its plain edges as Preferences › Display › Body edge color and width
  // say, or as they always were under an edited sketch (mitcad#3839).
  // The wireframe styles' colour of its edges resolved once (mitcad#5819).
  const PlainEdges plain{plainEdgeColor(entry), plainEdgeWidth(entry), wireEdgeColor(entry, color, componentColors)};
  if ((m_visualStyle == VisualStyle::Wireframe || paperFaces(m_visualStyle)) &&
      entry.style == BodyDisplay::Style::Normal && !inactive) {
    // For the UI tests (mitcad#5819): the colour each wireframe style draws
    // the body's edges in, when it changes.
    const QString style = m_visualStyle == VisualStyle::Wireframe ? QStringLiteral("wireframe")
                          : m_visualStyle == VisualStyle::WireframeHiddenEdges
                              ? QStringLiteral("wireframe with hidden edges")
                              : QStringLiteral("wireframe with visible edges only");
    const QString body = QString::fromStdString(entry.occurrence.empty() ? entry.uid
                                                                         : entry.uid + "@" + entry.occurrence);
    const QString key = body + QLatin1Char('|') + style;
    const QString wire = qtColor(plain.wire).name();
    if (m_loggedWireEdges.value(key) != wire) {
      m_loggedWireEdges.insert(key, wire);
      qDebug().noquote() << QStringLiteral("View wireframe edges %1 (%2): %3").arg(body, style, wire);
    }
  }
  entry.object = makeBody(*entry.shape,
                          inactive || seeThrough || translucent ? BodyDisplay::Style::Ghost : entry.style, color,
                         componentColors ? nullptr : &entry.appearance,
                         componentColors ? std::vector<BodyDisplay::FaceLook>{} : entry.faceLooks,
                         m_visualStyle, m_paper, entry.sectioned, entry.edges, entry.meshShading, grainOffset,
                         entry.grain, plain);
  if (timed) {
    steps.object = steps.lap();
  }
  if (const auto* textured = dynamic_cast<const TexturedBody*>(entry.object.get())) {
    // For the UI tests (mitcad#2186): which bodies the view draws with
    // textures, and (mitcad#2605) each one's grain offset.
    const QString look = QStringLiteral("View textured body %1: %2 textured looks, grain offset %3 %4")
                             .arg(QString::fromStdString(entry.uid))
                             .arg(textured->texturedLooks())
                             .arg(textured->grainOffset()[0], 0, 'f', 1)
                             .arg(textured->grainOffset()[1], 0, 'f', 1);
    if (!m_loggedTexturedBodies.contains(look)) {
      m_loggedTexturedBodies.insert(look);
      qDebug().noquote() << look;
    }
    // A Build panel's own grain (mitcad#2604): the way its textures run.
    if (const render::GrainDirection& along = textured->grainAlong()) {
      const QString grain = QStringLiteral("View textured body %1: grain along %2 %3 %4")
                                .arg(QString::fromStdString(entry.uid))
                                .arg((*along)[0], 0, 'f', 3)
                                .arg((*along)[1], 0, 'f', 3)
                                .arg((*along)[2], 0, 'f', 3);
      if (!m_loggedTexturedBodies.contains(grain)) {
        m_loggedTexturedBodies.insert(grain);
        qDebug().noquote() << grain;
      }
    }
  }
  if (entry.style == BodyDisplay::Style::New && entry.tone != 0) {
    // A piece beside another in the preview's second tone, a part that
    // joins pieces in its own (CommandDef::previewTone, mitcad#2691); less
    // see-through than the preview's blue (0.5), which over a light
    // background washed the dark tone out to nearly the blue's (1.15:1).
    entry.object->SetColor(entry.tone == 1 ? kPreviewPieceColor : kPreviewPartColor);
    entry.object->SetTransparency(entry.tone == 1 ? kPreviewPieceTransparency : kPreviewPartTransparency);
  }
  if (entry.meshShading) {
    // For the UI tests (mitcad#2852): which presentation draws a mesh body,
    // and whether its shaded faces come from its display copy.
    const AIS_Shape* object = entry.object.get();
    const auto* textured = dynamic_cast<const TexturedBody*>(object);
    const QString how = textured ? (textured->meshShading() ? QStringLiteral("shaded from its copy, textured")
                                                            : QStringLiteral("not shaded from its copy, textured"))
                        : dynamic_cast<const ColoredMeshBody*>(object) ? QStringLiteral("shaded from its copy, face colors")
                        : dynamic_cast<const ShadedMeshBody*>(object)  ? QStringLiteral("shaded from its copy")
                        : dynamic_cast<const AIS_ColoredShape*>(object)
                            ? QStringLiteral("not shaded from its copy, face colors")
                            : QStringLiteral("not shaded from its copy");
    const QString line = QStringLiteral("View mesh body %1 %2").arg(QString::fromStdString(entry.uid), how);
    if (!m_loggedMeshBodies.contains(line)) {
      m_loggedMeshBodies.insert(line);
      qDebug().noquote() << line;
    }
  }
  if (seeThrough) {
    const double fade = std::clamp(entry.fade, 0.0, 1.0);
    double transparency =
        faded ? std::max(fade, entry.transparent ? m_transparentLevel : 0.0) : m_transparentLevel;
    if (translucent) {
      // Never more solid than the style's other bodies (mitcad#3256).
      transparency = std::max(transparency, kGhostTransparency);
    }
    entry.object->SetTransparency(transparency);
    const occ::handle<Prs3d_Drawer>& drawer = entry.object->Attributes();
    drawer->SetFaceBoundaryDraw(true);
    const Quantity_Color edges = faded ? inactiveColor(plain.color, m_paper, fade) : plain.color;
    drawer->SetFaceBoundaryAspect(new Prs3d_LineAspect(edges, Aspect_TOL_SOLID, plain.width));
  }
  // A command's new body and tool previews are see-through: a closed one
  // without its back faces (mitcad#1575).
  if (entry.style == BodyDisplay::Style::New || entry.style == BodyDisplay::Style::Tool ||
      entry.style == BodyDisplay::Style::CutTool) {
    const bool culled = m_cullSeeThrough && cullHiddenBackFaces(entry.object);
    const QString look = QStringLiteral("View %1 %2: %3")
                             .arg(entry.style == BodyDisplay::Style::New ? QStringLiteral("new body")
                                                                         : QStringLiteral("tool body"))
                             .arg(QString::fromStdString(entry.uid))
                             .arg(seeThroughLook(entry.object, culled));
    if (look != m_loggedPreviewBodyLook) {
      m_loggedPreviewBodyLook = look;
      qDebug().noquote() << look;
    }
  }
  // An instanced set's shared objects (mitcad#3742) stay where the body's
  // shape is: each copy places them.
  const bool placed = !shared && !entry.placement.IsIdentity();
  if (placed) {
    entry.object->SetLocalTransformation(entry.placement.Transformation());
  }
  const bool normal = entry.style == BodyDisplay::Style::Normal;
  if (!shared) {
    PickInfo info;
    info.item = {SelectKind::Body, QString::fromStdString(entry.uid), QString(), QString()};
    if (geometry::body_kind(shape) == geometry::BodyKind::Mesh) {
      // Inputs of surface operations do not take it (mitcad#399).
      info.item.geometry = QStringLiteral("mesh");
    }
    info.item.occurrence = QString::fromStdString(entry.occurrence);
    info.body = entry.shape;
    const bool wire = normal && !inactive && m_visualStyle == VisualStyle::Wireframe;
    // A consumed tool where another occurrence shows it is picked there
    // (mitcad#561).
    const bool tool = entry.style == BodyDisplay::Style::Tool || entry.style == BodyDisplay::Style::CutTool;
    display(entry.object, wire ? AIS_WireFrame : AIS_Shaded, std::move(info), normal || tool);
    if (timed) {
      steps.shown = steps.lap(); // its presentation and picks computed
    }
  }
  entry.hiddenEdges.Nullify();
  entry.visibleEdges.Nullify();
  // A transparent body's edges are its own face boundaries.
  if (!normal || inactive || seeThrough || !drawsEdgeLayers(m_visualStyle)) {
    if (normal && !shared) {
      applyRenderedVisibility(entry);
    }
    return;
  }
  // The copies of its edges (mitcad#1633), the view's own: drawn as they
  // are, never meshed; a mesh body's edges from its mesh (mitcad#1553).
  const TopoDS_Shape edges = entry.edges ? entry.edges->drawn() : edgesOf(shape);
  // The dashed edges behind faces in the hidden-edge styles only; Wireframe
  // with Visible Edges Only has the edges in sight alone (mitcad#2155).
  // The dashes are pieces of the edges (mitcad#2661), so that a pan or an
  // orbit carries them with the body; drawn solid.
  if (drawsHiddenEdges(m_visualStyle)) {
    const occ::handle<HiddenEdgeLines> hidden = new HiddenEdgeLines(edges);
    hidden->setPeriod(hiddenDashPeriodNow());
    entry.hiddenEdges = hidden;
    drawWithoutMeshing(entry.hiddenEdges);
    // Dashed, or a Solid Line in a colour of its own (mitcad#3313).
    setEdgeStyle(entry.hiddenEdges, hiddenEdgeColor(), 1.0);
  }
  entry.visibleEdges = new AIS_Shape(edges);
  drawWithoutMeshing(entry.visibleEdges);
  setEdgeStyle(entry.visibleEdges, paperFaces(m_visualStyle) ? plain.wire : plain.color, plain.width);
  if (shared) {
    return; // the copies take their layers (showInstancedCopies)
  }
  for (const auto& [object, layer] :
       {std::pair{entry.hiddenEdges, m_hiddenLayer}, std::pair{entry.visibleEdges, m_edgeLayer}}) {
    if (object.IsNull()) {
      continue;
    }
    if (placed) {
      object->SetLocalTransformation(entry.placement.Transformation());
    }
    m_context->SetZLayer(object, layer);
    m_context->Display(object, AIS_WireFrame, -1, false);
  }
  applyRenderedVisibility(entry);
}

void OcctViewer::placeBody(BodyEntry& entry, const TopLoc_Location& placement) {
  entry.placement = placement;
  entry.occluder.reset(); // its faces placed anew when next asked
  for (const occ::handle<AIS_Shape>* object : {&entry.object, &entry.hiddenEdges, &entry.visibleEdges}) {
    if (!object->IsNull()) {
      m_context->SetLocation(*object, placement);
    }
  }
}

void OcctViewer::removeBody(BodyEntry& entry) {
  m_bodyStencilDirty = true;
  // A body with faces its display job could not mesh, kept in the record
  // while it lives: hidden, its faces still come to the timeline's hover
  // and must not be meshed by a highlight (mitcad#4652).
  if (entry.shape && !viewMeshes(*entry.shape)) {
    if (!m_leftBodies) {
      m_leftBodies = std::make_unique<UnmeshableBodies>();
    }
    m_leftBodies->note(entry.shape);
  }
  if (!entry.instanceLook.empty()) {
    removeInstancedCopy(entry);
    return;
  }
  remove(entry.object);
  for (occ::handle<AIS_Shape>* edges : {&entry.hiddenEdges, &entry.visibleEdges}) {
    if (!edges->IsNull()) {
      m_context->Remove(*edges, false);
      edges->Nullify();
    }
  }
}

namespace {

// The bodies set aside at most, the changes of the bodies they wait, and
// the least time a body took to draw for it to be set aside (mitcad#5397):
// a feature's edit of a dense design drew its one body anew three times,
// 1.5 to 2 s each; a quick one is drawn anew as before.
constexpr std::size_t kParkedBodies = 8;
constexpr std::uint64_t kParkedChanges = 8;
constexpr double kParkMinDrawMs = 40.0;

} // namespace

bool OcctViewer::ParkedLook::operator==(const ParkedLook& other) const {
  return style == other.style && paper == other.paper && componentColors == other.componentColors &&
         backgroundDark == other.backgroundDark && transparentLevel == other.transparentLevel &&
         cullSeeThrough == other.cullSeeThrough && hiddenEdgeStyle == other.hiddenEdgeStyle &&
         edgeColor.IsEqual(other.edgeColor) && edgeWidth == other.edgeWidth &&
         ignoreAppearances == other.ignoreAppearances;
}

OcctViewer::ParkedLook OcctViewer::parkedLook(const BodyEntry& entry) const {
  ParkedLook look;
  look.style = m_visualStyle;
  look.paper = m_paper;
  look.componentColors = m_componentColors;
  look.backgroundDark = m_backgroundDark;
  look.transparentLevel = m_transparentLevel;
  look.cullSeeThrough = m_cullSeeThrough;
  look.hiddenEdgeStyle = m_hiddenEdgeStyle;
  look.edgeColor = plainEdgeColor(entry);
  look.edgeWidth = plainEdgeWidth(entry);
  look.ignoreAppearances = m_bodyEdgeLook.ignoreAppearances; // mitcad#5819
  return look;
}

void OcctViewer::parkOrRemoveBody(const std::string& key, BodyEntry& entry) {
  // A normal body of its own objects, meshed to the end by its job, that
  // took long to draw: its objects are erased from the view, not removed,
  // so that its presentations and picks stay computed. A preview's, a
  // ghost, an inactive one or an instanced copy is removed as before. A
  // UI test sets the least time with MITCAD_TEST_PARK_MIN_DRAW_MS (0: every
  // such body), so that its small bodies are set aside too.
  static const double leastDrawMs = [] {
    bool set = false;
    const int ms = qEnvironmentVariableIntValue("MITCAD_TEST_PARK_MIN_DRAW_MS", &set);
    return set ? static_cast<double>(std::max(ms, 0)) : kParkMinDrawMs;
  }();
  const bool parks = entry.style == BodyDisplay::Style::Normal && !entry.ghosted && !entry.inactive &&
                     entry.instanceLook.empty() && !entry.object.IsNull() && entry.shape &&
                     viewMeshes(*entry.shape) && entry.drawMs >= leastDrawMs;
  if (!parks) {
    if (entry.drawMs >= leastDrawMs && entry.style == BodyDisplay::Style::Normal) {
      // For the UI tests (mitcad#5492): a slow body that goes all the same.
      const QString why = entry.ghosted                  ? QStringLiteral("a ghost")
                          : entry.inactive               ? QStringLiteral("inactive")
                          : !entry.instanceLook.empty()  ? QStringLiteral("an instanced copy")
                          : entry.object.IsNull()        ? QStringLiteral("no objects")
                          : !entry.shape                 ? QStringLiteral("no shape")
                          : entry.shape->display_interactive() ? QStringLiteral("a preview's stand-in")
                                                         : QStringLiteral("meshed by a job with faces left out");
      qDebug().noquote() << QStringLiteral("View body %1 not set aside: %2").arg(QString::fromStdString(key), why);
    }
    removeBody(entry);
    return;
  }
  m_bodyStencilDirty = true;
  m_pickInfo.erase(entry.object.get());
  m_inactiveObjects.erase(entry.object.get());
  m_context->Erase(entry.object, false);
  for (const occ::handle<AIS_Shape>* edges : {&entry.hiddenEdges, &entry.visibleEdges}) {
    if (!edges->IsNull()) {
      m_context->Erase(*edges, false);
    }
  }
  ParkedBody parked;
  parked.key = key;
  parked.look = parkedLook(entry);
  parked.change = m_bodyChanges;
  parked.entry = entry;
  m_parkedBodies.push_back(std::move(parked));
}

void OcctViewer::unparkBody(BodyEntry& entry) {
  m_bodyStencilDirty = true;
  // As drawBody displays a normal body's objects, from what they have.
  PickInfo info;
  info.item = {SelectKind::Body, QString::fromStdString(entry.uid), QString(), QString()};
  if (geometry::body_kind(entry.shape->occt()) == geometry::BodyKind::Mesh) {
    info.item.geometry = QStringLiteral("mesh"); // as drawBody (mitcad#399)
  }
  info.item.occurrence = QString::fromStdString(entry.occurrence);
  info.body = entry.shape;
  const bool wire = m_visualStyle == VisualStyle::Wireframe;
  display(entry.object, wire ? AIS_WireFrame : AIS_Shaded, std::move(info), true);
  for (const occ::handle<AIS_Shape>& edges : {entry.hiddenEdges, entry.visibleEdges}) {
    if (!edges.IsNull()) {
      m_context->Display(edges, AIS_WireFrame, -1, false);
    }
  }
  // The dashes at the zoom of now (updateHiddenEdgeDashes went over the
  // shown bodies only).
  const occ::handle<HiddenEdgeLines> hidden = occ::handle<HiddenEdgeLines>::DownCast(entry.hiddenEdges);
  if (!hidden.IsNull() && hidden->setPeriod(hiddenDashPeriodNow())) {
    m_context->Redisplay(hidden, false);
  }
  applyRenderedVisibility(entry);
}

void OcctViewer::dropParkedBodies(const QString& why) {
  if (m_parkedBodies.empty()) {
    return;
  }
  std::vector<ParkedBody> dropped = std::exchange(m_parkedBodies, {});
  QStringList keys;
  for (ParkedBody& parked : dropped) {
    keys << QString::fromStdString(parked.key);
    removeBody(parked.entry);
  }
  // For the UI tests (mitcad#5492): what let them go.
  qDebug().noquote() << QStringLiteral("View bodies set aside dropped: %1 (%2)")
                            .arg(keys.join(QStringLiteral(", ")), why);
  m_loggedParkedBodies = QStringLiteral("none");
  qDebug().noquote() << QStringLiteral("View bodies set aside: none");
}

void OcctViewer::logParkedMisses(const std::string& key, const BodyDisplay& body, BodyDisplay::Style style,
                                 bool inactive) {
  QStringList misses;
  for (const ParkedBody& parked : m_parkedBodies) {
    if (parked.key != key) {
      continue;
    }
    const BodyEntry& drawn = parked.entry;
    // The first of setBodies' comparisons that differs.
    QString miss;
    if (drawn.object.IsNull() || !drawn.object->Shape().IsEqual(body.shape->occt())) {
      miss = QStringLiteral("another shape");
    } else if (drawn.style != style || drawn.inactive != inactive || drawn.transparent != body.transparent) {
      miss = QStringLiteral("another style");
    } else if (drawn.component != body.component || drawn.componentColor != body.componentColor ||
               drawn.color != body.color || viewTextureKey(drawn.appearance) != viewTextureKey(body.appearance) ||
               !sameFaceColors(drawn.faceLooks, body.faceLooks) || drawn.grain != body.grain) {
      miss = QStringLiteral("another color");
    } else if (drawn.sectioned != body.sectioned || drawn.tone != body.tone || drawn.fade != body.fade ||
               drawn.sketchBackdrop != body.sketchBackdrop) {
      miss = QStringLiteral("another look");
    } else if (!(parked.look == parkedLook(drawn))) {
      miss = QStringLiteral("another look of the view");
    } else {
      miss = QStringLiteral("an instanced copy");
    }
    misses << miss;
  }
  if (!misses.isEmpty()) {
    qDebug().noquote() << QStringLiteral("View body %1 drawn anew; set aside with its key: %2")
                              .arg(QString::fromStdString(key), misses.join(QStringLiteral(", ")));
  }
}

void OcctViewer::trimParkedBodies() {
  // Those waiting since kParkedChanges changes go, then the quickest to
  // draw while more than kParkedBodies wait.
  std::vector<ParkedBody> kept;
  std::vector<ParkedBody> dropped;
  for (ParkedBody& parked : m_parkedBodies) {
    if (m_bodyChanges - parked.change > kParkedChanges) {
      dropped.push_back(std::move(parked));
    } else {
      kept.push_back(std::move(parked));
    }
  }
  if (kept.size() > kParkedBodies) {
    std::stable_sort(kept.begin(), kept.end(), [](const ParkedBody& a, const ParkedBody& b) {
      return a.entry.drawMs > b.entry.drawMs;
    });
    const auto over = kept.begin() + static_cast<std::ptrdiff_t>(kParkedBodies);
    std::move(over, kept.end(), std::back_inserter(dropped));
    kept.erase(over, kept.end());
  }
  m_parkedBodies = std::move(kept);
  for (ParkedBody& parked : dropped) {
    removeBody(parked.entry);
  }
  // For the UI tests (mitcad#5397): the bodies set aside, when that changes.
  QStringList keys;
  for (const ParkedBody& parked : m_parkedBodies) {
    keys << QString::fromStdString(parked.key);
  }
  const QString line = keys.isEmpty() ? QStringLiteral("none") : keys.join(QStringLiteral(", "));
  if (line != m_loggedParkedBodies) {
    m_loggedParkedBodies = line;
    qDebug().noquote() << QStringLiteral("View bodies set aside: %1").arg(line);
  }
}

namespace {

// The fewest copies of a body in one look that make an instanced set
// (mitcad#3742): a few are drawn as before, each by objects of its own; a
// component's pattern of many shares one presentation. A set keeps its
// copies when fewer are left, until the bodies are drawn anew.
constexpr std::size_t kInstancedCopies = 8;

} // namespace

std::string OcctViewer::instanceLook(const BodyEntry& entry) const {
  // A copy of a component's body (an occurrence's) in the look of every
  // other: a ghost, an inactive or a see-through body, a preview or a
  // sectioned one has looks and picks of its own.
  if (!entry.shape || entry.occurrence.empty() || !entry.nestCopy.empty() ||
      entry.style != BodyDisplay::Style::Normal || entry.ghosted || entry.inactive || entry.transparent ||
      entry.fade > 0.0 || entry.sectioned || entry.tone != 0 || drawnTranslucent(entry)) {
    return std::string();
  }
  // Textures are laid with each placed body's own offset into their images
  // (mitcad#2605): a textured copy is drawn by objects of its own.
  if (!viewTextureKey(entry.appearance).isEmpty() ||
      std::any_of(entry.faceLooks.begin(), entry.faceLooks.end(), [](const BodyDisplay::FaceLook& look) {
        return !viewTextureKey(look.appearance).isEmpty();
      })) {
    return std::string();
  }
  const TopoDS_Shape& shape = entry.shape->occt();
  if (shape.IsNull()) {
    return std::string();
  }
  // The same B-rep where its component has it, and what its look in the
  // view is made of (makeBody): its colour, its palette colour, its faces'
  // colours.
  QString look = QStringLiteral("%1|%2|%3|%4|%5")
                     .arg(static_cast<qulonglong>(reinterpret_cast<quintptr>(shape.TShape().get())), 0, 16)
                     .arg(static_cast<int>(shape.Orientation()))
                     .arg(static_cast<qulonglong>(shape.Location().HashCode()))
                     .arg(entry.color.isValid() ? entry.color.name(QColor::HexArgb) : QStringLiteral("-"))
                     .arg(entry.componentColor);
  // Its edges' look (mitcad#3839): under an edited sketch the default one.
  if (entry.sketchBackdrop) {
    look += QStringLiteral("|backdrop");
  }
  for (const BodyDisplay::FaceLook& face : entry.faceLooks) {
    look += QStringLiteral("|%1:").arg(face.color.isValid() ? face.color.name(QColor::HexArgb) : QStringLiteral("-"));
    for (const int index : face.faces) {
      look += QStringLiteral("%1,").arg(index);
    }
  }
  return look.toStdString();
}

void OcctViewer::showInstancedCopies() {
  m_bodyStencilDirty = true;
  if (m_instancesPending) {
    m_instancesPending = false;
    // The bodies showBody left here, by their looks.
    std::map<std::string, std::vector<BodyEntry*>> waiting;
    for (auto& [key, entry] : m_bodies) {
      (void)key;
      if (!entry.instanceLook.empty() && entry.object.IsNull()) {
        waiting[entry.instanceLook].push_back(&entry);
      }
    }
    // Picked as display() picks a body: by its faces.
    const int selectionMode = AIS_Shape::SelectionMode(TopAbs_FACE);
    for (auto& [look, entries] : waiting) {
      auto found = m_instanceSets.find(look);
      if (found == m_instanceSets.end() && entries.size() < kInstancedCopies) {
        for (BodyEntry* entry : entries) {
          entry->instanceLook.clear();
          drawBody(*entry);
        }
        continue;
      }
      const bool made = found == m_instanceSets.end();
      if (made) {
        // The shared objects, in the look of the first copy, where the
        // body's shape is.
        BodyEntry first = *entries.front();
        first.placement = TopLoc_Location();
        drawBody(first, true);
        InstanceSet set;
        set.body = first.object;
        set.hiddenEdges = first.hiddenEdges;
        set.visibleEdges = first.visibleEdges;
        set.edges = first.edges;
        set.meshShading = first.meshShading;
        set.displayMode = m_visualStyle == VisualStyle::Wireframe ? AIS_WireFrame : AIS_Shaded;
        set.bodySet = new InstancedSet();
        if (!set.hiddenEdges.IsNull()) {
          set.hiddenSet = new InstancedSet();
        }
        if (!set.visibleEdges.IsNull()) {
          set.visibleSet = new InstancedSet();
        }
        found = m_instanceSets.emplace(look, std::move(set)).first;
      }
      InstanceSet& set = found->second;
      for (BodyEntry* entry : entries) {
        entry->edges = set.edges;
        entry->meshShading = set.meshShading;
        const auto copyOf = [this, &set, entry](const occ::handle<AIS_Shape>& shared,
                                                const occ::handle<AIS_InteractiveObject>& into,
                                                std::optional<Graphic3d_ZLayerId> layer) {
          occ::handle<AIS_Shape> copy;
          if (shared.IsNull() || into.IsNull()) {
            return copy;
          }
          copy = new InstancedCopy(shared, set.edges, set.meshShading);
          if (!entry->placement.IsIdentity()) {
            copy->SetLocalTransformation(entry->placement.Transformation());
          }
          if (layer) {
            m_context->SetZLayer(copy, *layer);
          }
          into->AddChild(copy);
          return copy;
        };
        entry->object = copyOf(set.body, set.bodySet, std::nullopt);
        entry->hiddenEdges = copyOf(set.hiddenEdges, set.hiddenSet, m_hiddenLayer);
        entry->visibleEdges = copyOf(set.visibleEdges, set.visibleSet, m_edgeLayer);
        // Picked as drawBody's own object is: the copy's occurrence named.
        PickInfo info;
        info.item = {SelectKind::Body, QString::fromStdString(entry->uid), QString(), QString()};
        if (geometry::body_kind(entry->shape->occt()) == geometry::BodyKind::Mesh) {
          info.item.geometry = QStringLiteral("mesh");
        }
        info.item.occurrence = QString::fromStdString(entry->occurrence);
        info.body = entry->shape;
        m_pickInfo[entry->object.get()] = std::move(info);
        ++set.copies;
        if (!made) {
          // A copy joining a set already drawn: displayed as a child of it.
          m_context->Display(entry->object, set.displayMode, selectionMode, false);
          for (const occ::handle<AIS_Shape>* edges : {&entry->hiddenEdges, &entry->visibleEdges}) {
            if (!edges->IsNull()) {
              m_context->Display(*edges, AIS_WireFrame, -1, false);
            }
          }
          activatePicking(entry->object);
          applyRenderedVisibility(*entry);
        }
      }
      if (made) {
        // The set with every copy at once: one object for the context.
        m_context->Display(set.bodySet, set.displayMode, selectionMode, false);
        for (const occ::handle<AIS_InteractiveObject>* edges : {&set.hiddenSet, &set.visibleSet}) {
          if (!edges->IsNull()) {
            m_context->Display(*edges, AIS_WireFrame, -1, false);
          }
        }
        for (BodyEntry* entry : entries) {
          activatePicking(entry->object);
          applyRenderedVisibility(*entry);
        }
        // For the UI tests (mitcad#3742): each set as it is made.
        qDebug().noquote() << QStringLiteral("View instanced set %1: %2 copies%3")
                                  .arg(QString::fromStdString(entries.front()->uid))
                                  .arg(entries.size())
                                  .arg(set.hiddenSet.IsNull() && set.visibleSet.IsNull()
                                           ? QString()
                                           : QStringLiteral(", edges in their layers"));
      }
    }
  }
  logInstancedCopies();
}

void OcctViewer::removeInstancedCopy(BodyEntry& entry) {
  const bool drawn = !entry.object.IsNull();
  for (occ::handle<AIS_Shape>* object : {&entry.object, &entry.hiddenEdges, &entry.visibleEdges}) {
    if (object->IsNull()) {
      continue;
    }
    m_pickInfo.erase(object->get());
    PrsMgr_PresentableObject* const set = (*object)->Parent();
    m_context->Remove(*object, false);
    if (set != nullptr) {
      set->RemoveChild(*object);
    }
    object->Nullify();
  }
  const auto found = m_instanceSets.find(entry.instanceLook);
  entry.instanceLook.clear();
  if (!drawn || found == m_instanceSets.end()) {
    return;
  }
  InstanceSet& set = found->second;
  set.copies = set.copies > 0 ? set.copies - 1 : 0;
  if (set.copies == 0) {
    removeInstanceSet(set);
    m_instanceSets.erase(found);
  }
}

void OcctViewer::removeInstanceSet(InstanceSet& set) {
  for (occ::handle<AIS_InteractiveObject>* object : {&set.bodySet, &set.hiddenSet, &set.visibleSet}) {
    if (!object->IsNull()) {
      m_context->Remove(*object, false);
      object->Nullify();
    }
  }
  // The shared objects were never displayed; their pick structures, made
  // for no copy, go as the context lets a connected reference's go.
  for (occ::handle<AIS_Shape>* shared : {&set.body, &set.hiddenEdges, &set.visibleEdges}) {
    if (!shared->IsNull()) {
      m_context->Remove(*shared, false);
      shared->Nullify();
    }
  }
}

void OcctViewer::logInstancedCopies() {
  std::size_t own = 0;
  std::size_t copies = 0;
  for (const auto& [key, entry] : m_bodies) {
    (void)key;
    if (entry.object.IsNull()) {
      continue;
    }
    ++(entry.instanceLook.empty() ? own : copies);
  }
  const std::size_t sets = m_instanceSets.size();
  // The objects the context displays for the bodies: one per body drawn
  // alone, one per set.
  const QString line = QStringLiteral("%1 for %2 bodies (%3 drawn alone, %4 copies in %5 instanced %6)")
                           .arg(own + sets)
                           .arg(own + copies)
                           .arg(own)
                           .arg(copies)
                           .arg(sets)
                           .arg(sets == 1 ? QStringLiteral("set") : QStringLiteral("sets"));
  if (line != m_loggedInstances) {
    m_loggedInstances = line;
    qDebug().noquote() << QStringLiteral("View body objects: %1").arg(line);
    if (timingLogged()) {
      logSceneCost();
    }
  }
}

void OcctViewer::logSceneCost() const {
  // Each shape's triangles and edges once, as every body of it draws them.
  struct Cost {
    qint64 triangles = 0;
    qint64 edges = 0;
  };
  std::unordered_map<const TopoDS_TShape*, Cost> shapes;
  Cost drawn;
  Cost apart; // in the shapes that differ
  qint64 bodies = 0;
  for (const auto& [key, entry] : m_bodies) {
    (void)key;
    if (entry.object.IsNull() || !entry.shape || entry.shape->occt().IsNull()) {
      continue;
    }
    const TopoDS_Shape& shape = entry.shape->occt();
    const auto [found, first] = shapes.try_emplace(shape.TShape().get());
    Cost& cost = found->second;
    if (first) {
      for (TopExp_Explorer face(shape, TopAbs_FACE); face.More(); face.Next()) {
        TopLoc_Location location;
        const occ::handle<Poly_Triangulation>& mesh =
            BRep_Tool::Triangulation(TopoDS::Face(face.Current()), location);
        cost.triangles += mesh.IsNull() ? 0 : mesh->NbTriangles();
      }
      NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
      TopExp::MapShapes(shape, TopAbs_EDGE, edges);
      cost.edges = edges.Extent();
      apart.triangles += cost.triangles;
      apart.edges += cost.edges;
    }
    ++bodies;
    drawn.triangles += cost.triangles;
    drawn.edges += cost.edges;
  }
  const auto share = [](qint64 part, qint64 whole) { return whole > 0 ? 100 * part / whole : 0; };
  qDebug().noquote() << QStringLiteral("View scene cost: %1 bodies of %2 shapes, %3 triangles and %4 edges; repeated "
                                       "bodies draw %5% of the triangles and %6% of the edges")
                            .arg(bodies)
                            .arg(static_cast<qulonglong>(shapes.size()))
                            .arg(drawn.triangles)
                            .arg(drawn.edges)
                            .arg(share(drawn.triangles - apart.triangles, drawn.triangles))
                            .arg(share(drawn.edges - apart.edges, drawn.edges));
}

const ViewEdges* OcctViewer::bodyEdges(const geometry::Shape* body) const {
  if (body == nullptr) {
    return nullptr;
  }
  for (const auto& [key, entry] : m_bodies) {
    if (entry.edges && (entry.shape.get() == body || entry.edges->source().IsPartner(body->occt()))) {
      return entry.edges.get();
    }
  }
  return nullptr;
}

std::size_t OcctViewer::unmeshableFaces(const TopoDS_Shape& shape, const geometry::Shape* body) const {
  // The shown bodies (a body drawn at several places once) and the one the
  // highlight names, which a preview may draw in its place; then the
  // bodies shown before that the view still may not mesh (mitcad#4652: a
  // hidden body's faces, which the timeline's hover takes from every
  // body), held while their faces are looked at.
  const std::vector<std::shared_ptr<const geometry::Shape>> left =
      m_leftBodies ? m_leftBodies->alive() : std::vector<std::shared_ptr<const geometry::Shape>>();
  std::vector<const geometry::Shape*> bodies;
  bodies.reserve(m_bodies.size() + left.size() + 1);
  if (body != nullptr) {
    bodies.push_back(body);
  }
  for (const auto& [key, entry] : m_bodies) {
    (void)key;
    if (entry.shape) {
      bodies.push_back(entry.shape.get());
    }
  }
  for (const auto& shape : left) {
    bodies.push_back(shape.get());
  }
  std::sort(bodies.begin(), bodies.end());
  bodies.erase(std::unique(bodies.begin(), bodies.end()), bodies.end());
  return unmeshableHighlightFaces(shape, bodies);
}

occ::handle<AIS_Shape> OcctViewer::fineShape(const TopoDS_Shape& shape, const ViewEdges* first) const {
  if (shape.IsNull() || !TopExp_Explorer(shape, TopAbs_EDGE).More()) {
    return new AIS_Shape(shape);
  }
  std::vector<const ViewEdges*> caches;
  if (first != nullptr) {
    caches.push_back(first);
  }
  for (const auto& [key, entry] : m_bodies) {
    if (entry.edges && entry.edges.get() != first) {
      caches.push_back(entry.edges.get());
    }
  }
  return new FineEdges<AIS_Shape>(std::make_shared<const ViewEdges>(shape, caches), shape);
}

OcctViewer::EdgeDrawing OcctViewer::edgeDrawing(const std::string& uid) const {
  EdgeDrawing drawing;
  const auto found = std::find_if(m_bodies.begin(), m_bodies.end(),
                                  [&uid](const auto& body) { return body.second.uid == uid && body.second.edges; });
  if (found == m_bodies.end()) {
    return drawing;
  }
  const ViewEdges& edges = *found->second.edges;
  drawing.shown = true;
  drawing.edges = static_cast<int>(edges.size());
  drawing.drawnEdges = static_cast<int>(edges.drawnCount());
  drawing.seams = static_cast<int>(edges.seamCount());
  for (const auto& [key, copy] : edges.copies()) {
    TopLoc_Location location;
    const occ::handle<Poly_Polygon3D>& polygon = BRep_Tool::Polygon3D(copy, location);
    if (polygon.IsNull()) {
      continue;
    }
    const BRepAdaptor_Curve curve(copy);
    if (curve.GetType() != GeomAbs_Circle) {
      continue;
    }
    const double turn = std::abs(curve.LastParameter() - curve.FirstParameter());
    if (turn < 1e-3 || polygon->NbNodes() < 2) {
      continue;
    }
    const gp_Circ circle = curve.Circle();
    const double perQuarter = (polygon->NbNodes() - 1) / (turn / (0.5 * 3.14159265358979323846));
    drawing.fewestPerQuarter = drawing.circles == 0 ? perQuarter : std::min(drawing.fewestPerQuarter, perQuarter);
    ++drawing.circles;
    const NCollection_Array1<gp_Pnt>& nodes = polygon->Nodes();
    for (int i = nodes.Lower(); i < nodes.Upper(); ++i) {
      const gp_Pnt middle((nodes(i).XYZ() + nodes(i + 1).XYZ()) * 0.5);
      drawing.largestSag = std::max(drawing.largestSag, std::abs(circle.Radius() - middle.Distance(circle.Location())));
    }
  }
  for (const occ::handle<AIS_Shape>& highlight : m_highlights) {
    const auto* fine = dynamic_cast<const FineLines<AIS_Shape>*>(highlight.get());
    if (fine == nullptr || !fine->viewEdges()) {
      continue;
    }
    const auto [both, shared] = fine->viewEdges()->sharedWith(edges);
    drawing.highlightEdges += static_cast<int>(both);
    drawing.highlightShared += static_cast<int>(shared);
  }
  return drawing;
}

void OcctViewer::setComponentColors(bool on) {
  if (m_componentColors == on) {
    return;
  }
  m_componentColors = on;
  logSectionCaps();
  dropParkedBodies(QStringLiteral("component colors changed")); // mitcad#5492
  for (auto& [key, entry] : m_bodies) {
    removeBody(entry);
    showBody(entry);
  }
  showInstancedCopies();
  sceneChanged();
}

void OcctViewer::recolorComponentBodies() {
  if (!m_componentColors) {
    return;
  }
  // Drawn in the palette's colors before (mitcad#5492).
  dropParkedBodies(QStringLiteral("component colors changed"));
  for (auto& [key, entry] : m_bodies) {
    removeBody(entry);
    showBody(entry);
  }
  showInstancedCopies();
  sceneChanged();
}

void OcctViewer::redrawBodies() {
  // Their meshes changed (MainWindow::remeshDisplay): the bodies set aside
  // keep the presentations of the old ones (mitcad#5397).
  dropParkedBodies(QStringLiteral("bodies drawn anew"));
  for (auto& [key, entry] : m_bodies) {
    removeBody(entry);
    entry.occluder.reset(); // its faces' triangles anew when next asked
    showBody(entry);
  }
  showInstancedCopies();
  sceneChanged();
}

void OcctViewer::setVisualStyle(VisualStyle style) {
  if (style == m_visualStyle) {
    return;
  }
  m_visualStyle = style;
  logSectionCaps();
  // Drawn in the style before (mitcad#5492).
  dropParkedBodies(QStringLiteral("visual style changed"));
  for (auto& [key, entry] : m_bodies) {
    removeBody(entry);
    showBody(entry);
  }
  showInstancedCopies();
  // Shown or ended for the body under the pointer (mitcad#5160); the
  // presentations drawn anew are taken by sceneChanged's refresh.
  updateHoverReveal();
  logSeeThrough(); // the wireframe styles draw none see-through
  sceneChanged();
}

void OcctViewer::setProfiles(const std::vector<std::pair<ProfileKey, TopoDS_Shape>>& profiles,
                             const std::map<std::string, QString>& occurrences,
                             const std::set<ProfileKey>& unfilled) {
  ScopedTiming timing("display profiles");
  // A profile whose face is the one shown keeps its display (the main
  // window passes the same face while the region stays the same).
  // The faces are meshed here by their presentations (makeProfile) and no
  // model thread reads them (mitcad#1586): MainWindow::showProfiles builds
  // each anew from the sketch's region as numbers (geometry::profile_shape
  // makes new curves, edges and faces; on all cores from copies of the
  // numbers, PreparedProfile, mitcad#5257), takes them on the UI thread
  // and keeps them only in its own cache (m_profileFaces). The faces a
  // feature extrudes or lofts are made by the model's threads from the same
  // numbers, never these; so the background evaluation, a worker's job or a
  // fork shares no face, edge or curve record with them.
  std::map<ProfileKey, occ::handle<AIS_Shape>> shown = std::move(m_profiles);
  m_profiles.clear();
  // Drawn without fill now or not (mitcad#2194): whether that changed.
  const auto markUnfilled = [this, &unfilled](const ProfileKey& key, const occ::handle<AIS_Shape>& profile) {
    const bool now = unfilled.count(key) != 0;
    const bool was = m_unfilledProfiles.count(profile.get()) != 0;
    if (now) {
      m_unfilledProfiles.insert(profile.get());
    } else {
      m_unfilledProfiles.erase(profile.get());
    }
    return now != was;
  };
  int made = 0;
  // The new profiles, displayed after their faces are meshed on all cores
  // (mitcad#5257: a dense drawing's 203 new profiles, one a frame round 202
  // rings, took 2.7 s to display one after another).
  struct FreshProfile {
    ProfileKey key;
    occ::handle<AIS_Shape> profile;
    PickInfo info;
  };
  std::vector<FreshProfile> fresh;
  for (const auto& [key, face] : profiles) {
    const auto placed = occurrences.find(key.first);
    const QString occurrence = placed != occurrences.end() ? placed->second : QString();
    const auto existing = shown.find(key);
    if (existing != shown.end() && existing->second->Shape().IsEqual(face)) {
      const auto info = m_pickInfo.find(existing->second.get());
      if (info != m_pickInfo.end()) {
        info->second.item.occurrence = occurrence;
        // Pale outside the active component (mitcad#420); without fill
        // outside the outline set (mitcad#2194).
        const bool inactiveChanged = markInactive(existing->second, isInactiveItem(info->second.item));
        if (markUnfilled(key, existing->second) || inactiveChanged) {
          styleProfile(existing->second);
          m_context->Redisplay(existing->second, false);
        }
      }
      placeProfile(existing->second);
      m_profiles.emplace(key, existing->second);
      shown.erase(existing);
      continue;
    }
    ++made;
    occ::handle<AIS_Shape> profile = makeProfile(face, m_profileFillLook);
    PickInfo info;
    info.item = {SelectKind::Profile, QString::fromStdString(key.first),
                 QString::fromStdString(key.second), QStringLiteral("plane")};
    info.item.occurrence = occurrence;
    const bool inactive = markInactive(profile, isInactiveItem(info.item));
    if (markUnfilled(key, profile) || inactive) {
      styleProfile(profile); // pale outside the active component (mitcad#420), unfilled (mitcad#2194)
    }
    // The context's defaults under its own style, as its display links
    // them, before its face is meshed below.
    profile->Attributes()->SetLink(m_context->DefaultDrawer());
    fresh.push_back(FreshProfile{key, profile, std::move(info)});
  }
  // Each new face meshed as its shaded display meshes it (the deflection
  // its display computes: relative, from the face's box), each task its
  // own face, which nothing else holds (built for the view alone,
  // MainWindow::showProfiles); the display then finds the mesh made.
  {
    std::vector<std::pair<TopoDS_Shape, occ::handle<Prs3d_Drawer>>> faces;
    std::unordered_set<const TopoDS_TShape*> seen;
    for (const FreshProfile& entry : fresh) {
      const TopoDS_Shape& face = entry.profile->Shape();
      const occ::handle<Prs3d_Drawer>& drawer = entry.profile->Attributes();
      if (face.IsNull() || !drawer->IsAutoTriangulation() || !seen.insert(face.TShape().get()).second) {
        continue;
      }
      // Read through its own drawer; written to (the deviation found) only
      // in this one.
      occ::handle<Prs3d_Drawer> meshing = new Prs3d_Drawer();
      meshing->SetLink(drawer);
      meshing->SetTypeOfDeflection(Aspect_TOD_RELATIVE);
      faces.emplace_back(face, meshing);
    }
    OSD_Parallel::For(
        0, static_cast<int>(faces.size()),
        [&faces](int i) {
          const auto& [face, meshing] = faces[static_cast<std::size_t>(i)];
          try {
            StdPrs_ToolTriangulatedShape::Tessellate(face, meshing);
          } catch (const Standard_Failure&) {
            // Meshed by its display instead, as before.
          }
        },
        faces.size() < 2);
  }
  // Their outlines without the edges a shown curve of their sketch draws
  // (mitcad#5779), found before they are first displayed.
  {
    std::vector<std::pair<occ::handle<AIS_Shape>, QString>> outlined;
    outlined.reserve(fresh.size());
    for (const FreshProfile& entry : fresh) {
      outlined.emplace_back(entry.profile, entry.info.item.owner);
    }
    coverProfileOutlines(outlined, false);
  }
  for (FreshProfile& entry : fresh) {
    display(entry.profile, AIS_Shaded, std::move(entry.info), true);
    placeProfile(entry.profile); // through the bodies while an input takes profiles (mitcad#1222)
    m_profiles.emplace(entry.key, entry.profile);
  }
  for (const auto& [key, profile] : shown) {
    remove(profile);
  }
  // The profiles drawn without fill, when that changed (mitcad#2194).
  QStringList open;
  for (const auto& [key, profile] : m_profiles) {
    if (m_unfilledProfiles.count(profile.get()) != 0) {
      open << QStringLiteral("%1 %2").arg(QString::fromStdString(key.first), QString::fromStdString(key.second));
    }
  }
  const QString unfilledText =
      open.isEmpty() ? QStringLiteral("none")
                     : QStringLiteral("%1 [%2]").arg(open.size()).arg(open.join(QStringLiteral(", ")));
  if (unfilledText != m_loggedUnfilled) {
    m_loggedUnfilled = unfilledText;
    qDebug().noquote() << QStringLiteral("Profiles without fill: %1").arg(unfilledText);
  }
  updateProfilesThrough(); // mitcad#1931
  logSketchThrough();
  logProfileFill();     // mitcad#4496
  logProfileOutlines(); // mitcad#5779
  timing.setDetail(QStringLiteral("%1 profiles, %2 new").arg(profiles.size()).arg(made));
  sceneChanged();
}

void OcctViewer::removeSketchProfiles(const QString& sketch) {
  ScopedTiming timing("defer sketch profiles");
  const std::string uid = sketch.toStdString();
  for (auto it = m_profiles.begin(); it != m_profiles.end();) {
    if (it->first.first == uid) {
      remove(it->second);
      it = m_profiles.erase(it);
    } else {
      ++it;
    }
  }
  updateProfilesThrough(); // mitcad#1931
  logSketchThrough();
  logProfileOutlines(); // mitcad#5779
  sceneChanged();
}

void OcctViewer::setSketchEntities(const std::vector<SketchEntityDisplay>& entities) {
  ScopedTiming timing("display sketch entities");
  // An entity with the signature it was shown with keeps its display.
  // The entities' edges get their 3D polygons here, on the UI thread (cut
  // as the view's lines are, giveViewEdgePolygons, mitcad#1633; before,
  // their presentations meshed them by their size), and no model thread
  // reads them (mitcad#1586): sketchEntities (framework/ModelShapes) builds each
  // anew from the sketch query's numbers, projected and intersected curves
  // too (their geometry comes as numbers, not as the bodies' edges).
  SketchEntityKeys shown = std::move(m_sketchEntityKeys);
  m_sketchEntityKeys.clear();
  m_sketchEntityKeys.reserve(entities.size()); // mitcad#5392
  m_sketchEntities.clear();
  // Found again by activateAllPicking's next pass (mitcad#5495).
  m_sketchOwnPriority.clear();
  m_sketchOwnPriorityKnown = false;
  int made = 0;
  // Where the time goes (mitcad#4966), in the timing line's detail: the
  // entities kept, those made, their copies through the bodies (counted in
  // both too), the ones taken away, the logs and the highlights.
  QElapsedTimer parts;
  // And the time the window's thread waited for a processor meanwhile
  // (mitcad#5495), which a UI test's goal takes off.
  double waitedFrom = -1.0;
  if (timingLogged()) {
    parts.start();
    waitedFrom = processorWaitMs();
  }
  const auto now = [&parts] { return parts.isValid() ? parts.nsecsElapsed() : qint64(0); };
  qint64 keptNs = 0;
  qint64 madeNs = 0;
  qint64 throughNs = 0;
  m_sketchThroughRestyled = 0;
  // The new entities, made in three steps (mitcad#5257): their objects
  // (on all cores) and styles, their curves and picks on all cores, then
  // their display, in their order.
  struct FreshEntity {
    occ::handle<SketchEntityShape> object;
    PickInfo info;
    SketchEntityLook look;
    Graphic3d_ZLayerId layer = Graphic3d_ZLayerId_Top;
    bool isPoint = false;
    bool inactive = false;      // pale outside the active component (mitcad#420)
    bool throughWanted = false; // its copy through the bodies (sketchThroughWanted's test)
    // A curve's style, given with its picks on all cores, and a point's
    // marker image, found here (the images are shared per look) and given
    // there too (mitcad#5335: each point's own aspects, made one by one,
    // were a good part of a dense drawing's objects step).
    std::optional<SketchCurveStyle> style;
    occ::handle<Graphic3d_MarkerImage> pointImage;
    // Its picks as activatePicking gives them to a sketch entity, made
    // with its picks on all cores (mitcad#5636): the pick width in device
    // pixels (-1: its kind is not picked now, or its shape is neither a
    // vertex nor an edge, and activatePicking finds them on its display),
    // whether a construction curve's picks rank after an ordinary curve's,
    // and whether they were made (its picks computed without a failure).
    int pickPixels = -1;
    bool constructionCurve = false;
    bool picksReady = false;
  };
  // The kinds picked now and the device pixel ratio, read once for all the
  // new entities' picks (mitcad#5636), as activatePicking reads them for
  // each.
  const SelectFilter pickedKinds = activeKinds();
  const qreal pickRatio = devicePixelRatioF();
  // A new entity's object with all of it that no other entity's needs.
  // Reads the view's settings and the entity, writes the new object only:
  // run on all cores (mitcad#5495: all but the object itself was made one
  // by one on the window's thread, 0.2 s for a dense drawing).
  const auto makeFresh = [this, pickedKinds, pickRatio](const SketchEntityDisplay& entity) {
    FreshEntity entry;
    entry.isPoint = entity.geometry == QStringLiteral("point");
    // A curve with its pattern laid on it (mitcad#3076); solid ones drawn
    // as before. Drawn by the sketch batches of its layer (mitcad#5257).
    entry.object = entry.isPoint ? occ::handle<SketchEntityShape>(new SketchEntityShape(entity.shape))
                                 : occ::handle<SketchEntityShape>(new SketchDashLines(entity.shape));
    entry.object->Attributes()->SetAutoTriangulation(false);
    SketchEntityLook& look = entry.look;
    look.point = entry.isPoint;
    look.construction = entity.construction;
    look.centerline = entity.centerline;
    look.constrained = entity.constrained;
    look.reference = entity.reference;
    look.temporary = entity.temporary;
    look.darkFace = darkSketchFace(entity.faceColor);
    look.centre = entity.centre;
    look.lone = entity.lone;
    // Show points off (mitcad#1705, mitcad#1764): no marker on a curve's
    // points, still pickable; a lone point as a cross (mitcad#3669).
    look.hidden = sketchPointHidden(look);
    look.crossed = sketchPointCrossed(look);
    SelectionItem& item = entry.info.item;
    item.kind = entry.isPoint ? SelectKind::SketchPoint : SelectKind::SketchCurve;
    item.owner = entity.sketch;
    item.name = entity.id;
    item.geometry = entity.geometry;
    item.occurrence = entity.occurrence;
    entry.inactive = isInactiveItem(item);
    entry.throughWanted = !look.hidden && sketchDrawnThrough(entity.sketch);
    if (entry.isPoint) {
      // Its hover in the points' layer too (mitcad#897).
      entry.object->SetDynamicHilightAttributes(m_sketchPointHover);
    }
    // Its layer before it is displayed (mitcad#4966): its highlights'
    // presentation is made there, not moved there afterwards.
    entry.layer = entry.isPoint ? m_sketchPointLayer : Graphic3d_ZLayerId_Top;
    entry.object->SetZLayer(entry.layer);
    // Its own display draws nothing (mitcad#5257) and makes no
    // presentation (mitcad#5495): a batch of its layer draws it with the
    // others; its hover and highlights draw its wireframe, which is what
    // it drew itself before.
    entry.object->SetDisplayMode(SketchEntityShape::kBatchedMode);
    entry.object->SetHilightMode(AIS_WireFrame);
    entry.object->displayWithoutPresentation();
    // Its pick width as activatePicking finds it for a sketch entity that
    // is no highlight: a vertex's or an edge's, when its kind is picked now
    // (mitcad#5636). Any other case is left to activatePicking.
    if (pickedKinds.testFlag(item.kind) && !entity.shape.IsNull()) {
      switch (entity.shape.ShapeType()) {
      case TopAbs_VERTEX:
        entry.pickPixels = qRound(kVertexSensitivity * pickRatio);
        break;
      case TopAbs_EDGE:
      case TopAbs_WIRE:
        entry.pickPixels = qRound(kEdgeSensitivity * pickRatio);
        break;
      default:
        break;
      }
    }
    entry.constructionCurve = look.construction && !look.point;
    return entry;
  };
  // Each entity's key and whether it is kept, then the objects of those not
  // kept, on all cores (mitcad#5335): 50 192 for a dense drawing's open.
  // Only read here, `shown` is changed in the loop below.
  const std::size_t count = entities.size();
  std::vector<QString> keys(count);
  std::vector<unsigned char> isNew(count, 0);
  const qint64 premadeStart = now(); // in the objects' step
  OSD_Parallel::For(
      0, static_cast<int>(count),
      [&entities, &keys, &isNew, &shown](int i) {
        const std::size_t at = static_cast<std::size_t>(i);
        const SketchEntityDisplay& entity = entities[at];
        if (entity.shape.IsNull()) {
          return;
        }
        keys[at] = QStringLiteral("%1/%2@%3").arg(entity.sketch, entity.id, entity.occurrence);
        const auto existing = shown.find(keys[at]);
        if (existing == shown.end() || entity.signature.isEmpty() || existing->second.first != entity.signature) {
          isNew[at] = 1;
        }
      },
      count < 64);
  std::vector<std::size_t> freshAt;
  freshAt.reserve(static_cast<std::size_t>(std::count(isNew.begin(), isNew.end(), static_cast<unsigned char>(1))));
  for (std::size_t at = 0; at < count; ++at) {
    if (isNew[at] != 0) {
      freshAt.push_back(at);
    }
  }
  std::vector<FreshEntity> fresh(freshAt.size());
  OSD_Parallel::For(
      0, static_cast<int>(freshAt.size()),
      [&entities, &fresh, &freshAt, &makeFresh](int i) {
        const std::size_t at = static_cast<std::size_t>(i);
        fresh[at] = makeFresh(entities[freshAt[at]]);
      },
      freshAt.size() < 64);
  std::size_t nextFresh = 0;          // the next of them the loop below comes to
  std::vector<FreshEntity> shownTwice; // made there: a kept entity's key given again
  madeNs += now() - premadeStart;
  // The sketches whose shown curves are made or taken away: their regions'
  // outlines found again below (mitcad#5779).
  std::set<QString> changedSketches;
  const QString* lastChanged = nullptr; // the entities come sketch by sketch
  // Room for the new ones in the maps by object (mitcad#5392): not grown
  // step by step through a dense drawing's tens of thousands.
  m_sketchEntityLooks.reserve(m_sketchEntityLooks.size() + fresh.size());
  m_pickInfo.reserve(m_pickInfo.size() + fresh.size());
  // A curve's style or a point's marker image, for the entity itself or its
  // copy through the bodies: found again only when the look, or whether it
  // is drawn pale, differs from the last one's (mitcad#5495: nothing else
  // of an entity decides them, and a drawing's curves are drawn alike).
  struct StyledAs {
    bool known = false;
    SketchEntityLook look;
    bool inactive = false;
    SketchCurveStyle style;
    occ::handle<Graphic3d_MarkerImage> image;
  };
  std::array<StyledAs, 4> lastStyled; // curves, points, and the copies of each
  const auto styledAs = [this, &lastStyled, pickRatio](const occ::handle<SketchEntityShape>& object,
                                                       const SketchEntityLook& look, bool inactive,
                                                       bool through) -> const StyledAs& {
    const std::size_t kind = (look.point ? 1U : 0U) + (through ? 2U : 0U);
    StyledAs& last = lastStyled[kind];
    if (!last.known || last.inactive != inactive || !(last.look == look)) {
      last.known = true;
      last.look = look;
      last.inactive = inactive;
      if (look.point) {
        last.image = sketchPointImage(object, look, through, pickRatio);
      } else {
        last.style = sketchCurveStyle(object, look, through);
      }
    }
    return last;
  };
  // Whether a kept entity may be drawn pale, or was: looked at only then.
  const bool anyInactive = ghostsShown() || !m_inactiveObjects.empty();
  for (std::size_t at = 0; at < count; ++at) {
    const SketchEntityDisplay& entity = entities[at];
    if (entity.shape.IsNull()) {
      continue;
    }
    const qint64 entityStart = now();
    const QString& key = keys[at];
    const auto existing = isNew[at] != 0 ? shown.end() : shown.find(key);
    if (existing != shown.end()) {
      // Pale outside the active component (mitcad#420): the same entity
      // may be the edited sketch's now, or no longer.
      const occ::handle<AIS_Shape>& kept = existing->second.second;
      const auto look = m_sketchEntityLooks.find(kept.get());
      if (anyInactive && look != m_sketchEntityLooks.end()) {
        const auto info = m_pickInfo.find(kept.get());
        if (info != m_pickInfo.end() && markInactive(kept, isInactiveItem(info->second.item))) {
          styleSketchEntity(kept, look->second);
          redisplaySketchEntity(kept);
        }
      }
      if (look != m_sketchEntityLooks.end()) {
        const qint64 throughStart = now();
        updateSketchThrough(kept, look->second); // mitcad#1762
        throughNs += now() - throughStart;
        // The face under it took another appearance (mitcad#2034).
        const bool darkFace = darkSketchFace(entity.faceColor);
        if (darkFace != look->second.darkFace) {
          look->second.darkFace = darkFace;
          updateSketchHalo(kept, look->second);
        }
      }
      m_sketchEntities.push_back(existing->second.second);
      // Its entry moved over whole (mitcad#5335): no copy of its key,
      // signature and object, nor a new node, for each kept entity.
      m_sketchEntityKeys.insert(shown.extract(existing));
      keptNs += now() - entityStart;
      continue;
    }
    ++made;
    if (isNew[at] == 0) {
      shownTwice.push_back(makeFresh(entity));
    }
    FreshEntity& entry = isNew[at] != 0 ? fresh[nextFresh++] : shownTwice.back();
    const occ::handle<SketchEntityShape>& object = entry.object;
    markInactive(object, entry.inactive); // pale outside the active component (mitcad#420)
    // A curve's style and a point's marker image found now, given below
    // on all cores (as styleSketchEntity gives them).
    const StyledAs& styled = styledAs(object, entry.look, entry.inactive, false);
    if (entry.isPoint) {
      entry.pointImage = styled.image;
    } else {
      entry.style = styled.style;
    }
    m_sketchEntityLooks[object.get()] = entry.look;
    m_sketchEntities.push_back(object);
    // A key shown twice (not expected) keeps the first in the map; the
    // other is displayed with the rest and taken away below.
    if (!m_sketchEntityKeys.emplace(key, std::make_pair(entity.signature, object)).second) {
      shown.emplace(key + QStringLiteral("#%1").arg(made), std::make_pair(QString(), object));
      m_sketchEntities.pop_back();
    }
    if (lastChanged == nullptr || *lastChanged != entity.sketch) {
      changedSketches.insert(entity.sketch);
      lastChanged = &entity.sketch;
    }
    madeNs += now() - entityStart;
  }
  for (FreshEntity& entry : shownTwice) {
    fresh.push_back(std::move(entry));
  }
  // The new entities' curves and picks on all cores (mitcad#5257: a dense
  // drawing's 50192 entities, made one by one on the window's thread,
  // took seconds). Each curve cut as every line of the view is
  // (mitcad#1633, view/ViewEdges.hpp), in its own edge, which no model
  // thread reads (mitcad#1586): a projected curve lies on the body's edge
  // under it, and the curve's highlight (cut the same) on the curve; drawn
  // from that polyline, never meshed by its size. Then each entity's picks
  // (the whole entity, the mode its display activates), from that
  // polyline: each task computes its own object's only, which nothing
  // else holds yet; its display then finds them computed.
  const qint64 freshStart = now();
  const qint64 objectsNs = madeNs;
  {
    std::vector<TopoDS_Shape> shapes;
    shapes.reserve(fresh.size());
    for (const FreshEntity& entity : fresh) {
      shapes.push_back(entity.object->Shape());
    }
    giveViewEdgePolygons(shapes);
  }
  const qint64 curvesNs = now() - freshStart;
  // Before its picks, a curve's style found above (mitcad#5257), a point's
  // marker image (mitcad#5335), then the context's defaults under its own
  // style, as its display links them.
  const occ::handle<Prs3d_Drawer> defaults = m_context->DefaultDrawer();
  OSD_Parallel::For(
      0, static_cast<int>(fresh.size()),
      [&fresh, &defaults](int i) {
        FreshEntity& entity = fresh[static_cast<std::size_t>(i)];
        const occ::handle<SketchEntityShape>& object = entity.object;
        if (entity.style) {
          applySketchCurveStyle(object, *entity.style);
        }
        if (entity.isPoint) {
          setPointImage(object, entity.pointImage);
        }
        object->Attributes()->SetLink(defaults);
        try {
          object->RecomputePrimitives(0);
          // Their search trees built as the display's own computation
          // builds them.
          if (const occ::handle<SelectMgr_Selection>& selection = object->Selection(0); !selection.IsNull()) {
            StdSelect_BRepSelectionTool::PreBuildBVH(selection);
            // Its pick width and a construction curve's rank, given here
            // as activatePicking gives them after the display (mitcad#5636):
            // the display then activates the picks as they are, and the
            // window's thread does not go through each entity's modes
            // again. Each task changes its own object's picks only.
            if (entity.pickPixels >= 0) {
              selection->SetSensitivity(entity.pickPixels);
              if (entity.constructionCurve) {
                const TopExp_Explorer edge(object->Shape(), TopAbs_EDGE);
                if (edge.More()) {
                  const int priority =
                      StdSelect_BRepSelectionTool::GetStandardPriority(edge.Current(), TopAbs_SHAPE) - 1;
                  for (const occ::handle<SelectMgr_SensitiveEntity>& sensitive : selection->Entities()) {
                    sensitive->BaseSensitive()->OwnerId()->SetPriority(priority);
                  }
                }
              }
              entity.picksReady = true;
            }
          }
        } catch (const Standard_Failure&) {
          // Computed on its display instead, as before.
        }
      },
      fresh.size() < 64);
  const qint64 picksNs = now() - freshStart - curvesNs;
  // The new entities' copies through the bodies (mitcad#1762), made as
  // updateSketchThrough makes them: here, their curves' styles given on
  // all cores below (mitcad#5257).
  // The copies themselves made there too, a point's with its marker image
  // found here (mitcad#5335).
  struct FreshThrough {
    occ::handle<SketchEntityShape> of;
    occ::handle<SketchEntityShape> copy;
    const SketchEntityLook* look = nullptr;
    std::optional<SketchCurveStyle> style;
    occ::handle<Graphic3d_MarkerImage> pointImage;
  };
  std::vector<FreshThrough> throughs;
  // The batches' room for the new entities and, at most, a copy of each
  // (mitcad#5910).
  m_sketchBatches->reserve(2 * fresh.size());
  for (FreshEntity& entity : fresh) {
    const occ::handle<SketchEntityShape>& object = entity.object;
    if (entity.picksReady) {
      // Its picks made on all cores with the width and rank
      // activatePicking would give them (mitcad#5636): displayed as
      // display() displays a sketch entity, with its one pick mode, and
      // not gone through again (a dense drawing's 50192 entities each
      // read their modes back and set their width once more here). A
      // sketch entity takes no screen-sized transform (origin and datums
      // only).
      m_pickInfo[object.get()] = std::move(entity.info);
      m_context->Display(object, SketchEntityShape::kBatchedMode, 0, false);
    } else {
      display(object, SketchEntityShape::kBatchedMode, std::move(entity.info), true);
    }
    // Over the faces a sketch lies on; points after the curves and their
    // highlights (mitcad#897): its batch draws it in its layer at its
    // priority.
    m_sketchBatches->add(object, entity.layer,
                         entity.isPoint ? kSketchPointPriority : Graphic3d_DisplayPriority_Normal);
    updateSketchHalo(object, entity.look);
  }
  {
    // The edited sketch's copies through the bodies (mitcad#1762).
    const qint64 throughStart = now();
    throughs.reserve(static_cast<std::size_t>(std::count_if(
        fresh.begin(), fresh.end(), [](const FreshEntity& entity) { return entity.throughWanted; })));
    for (const FreshEntity& entity : fresh) {
      // Not wanted (a hidden point, a sketch not drawn through): a new
      // entity has no copy to take away (mitcad#5392: not looked up).
      if (!entity.throughWanted) {
        continue;
      }
      if (m_sketchEntityThrough.count(entity.object.get()) != 0) {
        updateSketchThrough(entity.object, entity.look);
        continue;
      }
      FreshThrough through;
      through.of = entity.object;
      through.look = &entity.look;
      // Styled as styleSketchThrough styles it: a point's marker image,
      // shared per look, or the curve's style.
      const StyledAs& styled = styledAs(entity.object, entity.look, entity.inactive, true);
      if (entity.look.point) {
        through.pointImage = styled.image;
      } else {
        through.style = styled.style;
      }
      throughs.push_back(std::move(through));
    }
    const Graphic3d_ZLayerId throughLayer = m_sketchThroughLayer;
    OSD_Parallel::For(
        0, static_cast<int>(throughs.size()),
        [&throughs, throughLayer](int i) {
          FreshThrough& through = throughs[static_cast<std::size_t>(i)];
          // The entity's own edge, with the polygons it was given (one
          // shape, drawn from that polyline, never meshed by its size); a
          // curve's dashes laid on it (mitcad#3076).
          const TopoDS_Shape& shape = through.of->Shape();
          through.copy = through.look->point ? occ::handle<SketchEntityShape>(new SketchEntityShape(shape))
                                             : occ::handle<SketchEntityShape>(new SketchDashLines(shape));
          through.copy->Attributes()->SetAutoTriangulation(false);
          through.copy->SetZLayer(throughLayer); // made in its layer (mitcad#4966)
          if (through.look->point) {
            setPointImage(through.copy, through.pointImage);
          } else if (through.style) {
            applySketchCurveStyle(through.copy, *through.style);
          }
        },
        throughs.size() < 64);
    m_sketchEntityThrough.reserve(m_sketchEntityThrough.size() + throughs.size());
    m_sketchThroughStyles.reserve(m_sketchThroughStyles.size() + throughs.size());
    for (const FreshThrough& through : throughs) {
      // Not displayed itself, nor picked (mitcad#5257): the batch of the
      // copies' layer draws it with the others.
      m_sketchBatches->add(through.copy, m_sketchThroughLayer);
      m_sketchEntityThrough[through.of.get()] = through.copy;
      // Its style taken from what it was given (mitcad#5392), as
      // sketchThroughStyle finds it: not found a second time.
      SketchThroughStyle given;
      if (through.look->point) {
        given.image = through.pointImage.get();
      } else if (through.style) {
        given = sketchThroughStyleOf(*through.style);
      } else {
        given = sketchThroughStyle(through.of, *through.look);
      }
      m_sketchThroughStyles[through.of.get()] = given;
    }
    throughNs += now() - throughStart;
  }
  const qint64 displayNs = now() - freshStart - curvesNs - picksNs;
  madeNs += now() - freshStart;
  const qint64 removeStart = now();
  const auto removed = shown.size();
  for (const auto& [key, entry] : shown) {
    if (const auto info = m_pickInfo.find(entry.second.get()); info != m_pickInfo.end()) {
      changedSketches.insert(info->second.item.owner); // mitcad#5779
    }
    removeSketchThrough(entry.second.get());
    m_sketchBatches->remove(entry.second.get()); // mitcad#5257
    m_sketchEntityLooks.erase(entry.second.get());
    const auto halo = m_sketchEntityHalos.find(entry.second.get());
    if (halo != m_sketchEntityHalos.end()) {
      m_context->Remove(halo->second, false);
      m_sketchEntityHalos.erase(halo);
    }
    remove(entry.second);
  }
  // The regions of those sketches: their edges on the curves shown now
  // (mitcad#5779), timed apart from the entities taken away (mitcad#5495).
  const qint64 outlinesStart = now();
  if (!changedSketches.empty()) {
    coverProfileOutlinesOf(&changedSketches);
  }
  const qint64 logStart = now();
  updateReadableHovers(); // a command input's hover on them (mitcad#3180)
  logSketchHalos(); // with the fully constrained curves' lines and their copies' (logConstrainedCurves)
  logSketchLayers();
  logSketchPointMarkers();
  // The copies through the bodies are all made by now: their curves'
  // lines were logged with the halos, not gone through again (mitcad#5335).
  logSketchThrough(false);
  // For UI tests (mitcad#286): per shown sketch (and the occurrence placing
  // it), how many of its entities take the fully constrained colour and how
  // many the unconstrained blue; construction, centre lines and projected
  // geometry have colours of their own and are not counted.
  std::vector<std::pair<QString, std::pair<int, int>>> colours;
  // The entities come sketch by sketch: the label is made and looked up
  // when the sketch or its occurrence changes, not for each entity
  // (mitcad#5910: a dense drawing's 50 192 entities, placed by an
  // occurrence, each formatted "<sketch> in <occurrence>" at every refresh).
  const SketchEntityDisplay* previous = nullptr;
  std::size_t current = 0;
  for (const SketchEntityDisplay& entity : entities) {
    if (previous == nullptr || entity.sketch != previous->sketch || entity.occurrence != previous->occurrence) {
      const QString shownAs = entity.occurrence.isEmpty()
                                  ? entity.sketch
                                  : QStringLiteral("%1 in %2").arg(entity.sketch, entity.occurrence);
      const auto counts = std::find_if(colours.begin(), colours.end(),
                                       [&shownAs](const auto& entry) { return entry.first == shownAs; });
      if (counts == colours.end()) {
        colours.emplace_back(shownAs, std::make_pair(0, 0));
        current = colours.size() - 1;
      } else {
        current = static_cast<std::size_t>(counts - colours.begin());
      }
      previous = &entity;
    }
    if (entity.shape.IsNull() || entity.reference || entity.construction || entity.centerline) {
      continue;
    }
    std::pair<int, int>& counts = colours[current].second;
    ++(entity.constrained ? counts.first : counts.second);
  }
  QStringList logged;
  for (const auto& [shownAs, counts] : colours) {
    logged << QStringLiteral("%1 %2 fully constrained, %3 unconstrained")
                  .arg(shownAs)
                  .arg(counts.first)
                  .arg(counts.second);
  }
  const QString line = logged.isEmpty() ? QStringLiteral("none") : logged.join(QStringLiteral("; "));
  if (line != m_loggedSketchColours) {
    m_loggedSketchColours = line;
    qDebug().noquote() << QStringLiteral("Sketch colours: %1").arg(line);
  }
  const qint64 highlightStart = now();
  // A selected curve now construction geometry or a centre line, or no
  // longer: its highlight in its new line type (mitcad#1619).
  refreshSketchHighlightLines();
  sceneChanged();
  const auto ms = [](qint64 ns) { return QString::number(static_cast<double>(ns) / 1.0e6, 'f', 1); };
  // The copies through the bodies: their time and how many of the kept
  // entities' copies were computed again (none while their style stays).
  const QString throughText =
      QStringLiteral("%1 ms (%2 computed again)").arg(ms(throughNs)).arg(m_sketchThroughRestyled);
  const double waitedTo = waitedFrom >= 0.0 ? processorWaitMs() : -1.0;
  const QString waitedText = waitedTo >= 0.0 ? QStringLiteral("; waited for a processor %1 ms")
                                                   .arg(std::max(0.0, waitedTo - waitedFrom), 0, 'f', 1)
                                             : QString();
  timing.setDetail(QStringLiteral("%1 entities, %2 new; kept %3 ms, made %4 ms, through the bodies %5, "
                                  "%6 taken away %7 ms, regions' outlines %8 ms, logs %9 ms, highlights %10 ms")
                       .arg(static_cast<qulonglong>(entities.size()))
                       .arg(made)
                       .arg(ms(keptNs), ms(madeNs), throughText)
                       .arg(static_cast<qulonglong>(removed))
                       .arg(ms(outlinesStart - removeStart), ms(logStart - outlinesStart),
                            ms(highlightStart - logStart), ms(now() - highlightStart)) +
                   // The made ones' steps (mitcad#5257): objects and
                   // styles, polylines and picks on all cores, display
                   // (with their copies through the bodies).
                   (made == 0 ? QString()
                              : QStringLiteral("; made in steps: objects %1 ms, polylines %2 ms, picks %3 ms, "
                                               "display %4 ms")
                                    .arg(ms(objectsNs), ms(curvesNs), ms(picksNs), ms(displayNs))) +
                   waitedText);
}

QImage OcctViewer::sketchPointMarker(const occ::handle<AIS_Shape>& object, const SketchEntityLook& look,
                                     QString& key, bool draw) const {
  // A light fill with an outline that tells the point's state, apart
  // from the selection's blue on either background (mitcad#946); faded as
  // the curves are.
  const sketch::PointState state = look.reference      ? sketch::PointState::Reference
                                   : look.construction ? sketch::PointState::Construction
                                   : look.constrained  ? sketch::PointState::Constrained
                                                       : sketch::PointState::Free;
  const sketch::PointMarkerLook plain = sketch::pointMarkerLook(state, m_backgroundDark);
  const sketch::PointMarkerLook marker = drawnInactive(object) ? sketch::fadedLook(plain, m_paper, kInactiveFade)
                                         : look.temporary ? sketch::fadedLook(plain, m_paper, kTemporaryFade)
                                                          : plain;
  const double ratio = devicePixelRatioF();
  if (look.hidden) {
    // Show points off (mitcad#1705): an image of the marker's size with
    // nothing in it.
    key = QStringLiteral("hidden %1").arg(ratio);
    if (!draw) {
      return QImage();
    }
    QImage blank = sketch::pointMarkerImage(plain, ratio);
    blank.fill(Qt::transparent);
    return blank;
  }
  if (look.crossed) {
    // A lone point with Show points off (mitcad#3669): a small cross in the
    // marker's colours, so that it can be found.
    key = sketch::pointCrossKey(marker, ratio);
    return draw ? sketch::pointCrossImage(marker, ratio) : QImage();
  }
  key = sketch::pointMarkerKey(marker, ratio);
  return draw ? sketch::pointMarkerImage(marker, ratio) : QImage();
}

occ::handle<Graphic3d_MarkerImage> OcctViewer::sketchPointImage(const occ::handle<AIS_Shape>& object,
                                                                const SketchEntityLook& look, bool through,
                                                                double ratio) const {
  // Found once per look (mitcad#5335), by what sketchPointMarker reads:
  // the point's state, whether it is drawn inactive, temporary, hidden or
  // crossed, the copy through the bodies, the background, the paper's
  // color and the device pixel ratio.
  const int state = look.reference ? 1 : look.construction ? 2 : look.constrained ? 3 : 0;
  const int flags = state | (drawnInactive(object) ? 1 << 2 : 0) | (look.temporary ? 1 << 3 : 0) |
                    (look.hidden ? 1 << 4 : 0) | (look.crossed ? 1 << 5 : 0) | (through ? 1 << 6 : 0) |
                    (m_backgroundDark ? 1 << 7 : 0) | (m_paper.isValid() ? 1 << 8 : 0);
  const SketchPointImageKey known(flags, static_cast<unsigned int>(m_paper.rgba()),
                                  ratio > 0.0 ? ratio : devicePixelRatioF());
  if (const auto found = m_sketchPointImages.find(known); found != m_sketchPointImages.end()) {
    return found->second;
  }
  const occ::handle<Graphic3d_MarkerImage> image = sketchPointImageOf(object, look, through);
  if (!image.IsNull()) {
    m_sketchPointImages.emplace(known, image);
  }
  return image;
}

occ::handle<Graphic3d_MarkerImage> OcctViewer::sketchPointImageOf(const occ::handle<AIS_Shape>& object,
                                                                  const SketchEntityLook& look, bool through) const {
  QString key;
  sketchPointMarker(object, look, key, false);
  if (through) {
    key += QStringLiteral(" through");
  }
  if (const occ::handle<Graphic3d_MarkerImage> known = knownSketchMarkerImage(key); !known.IsNull()) {
    return known;
  }
  QString drawn;
  QImage image = sketchPointMarker(object, look, drawn);
  if (through) {
    // The marker's own image faint (kSketchThroughOpacity), shared per look.
    image = image.convertToFormat(QImage::Format_ARGB32);
    for (int row = 0; row < image.height(); ++row) {
      auto* pixels = reinterpret_cast<QRgb*>(image.scanLine(row));
      for (int column = 0; column < image.width(); ++column) {
        const QRgb pixel = pixels[column];
        pixels[column] = qRgba(qRed(pixel), qGreen(pixel), qBlue(pixel),
                               static_cast<int>(std::lround(qAlpha(pixel) * kSketchThroughOpacity)));
      }
    }
  }
  return sketchMarkerImage(key, image);
}

Quantity_Color OcctViewer::sketchCurveColor(const occ::handle<AIS_Shape>& object, const SketchEntityLook& look) const {
  // Construction curves keep their dashes and take the constrained colour
  // when fully constrained (mitcad#3685).
  const Quantity_Color fixed = m_backgroundDark ? kConstrainedColorDark : kConstrainedColor;
  // Free ones in Construction curve color (mitcad#4680), the role's orange
  // without one.
  const Quantity_Color construction = m_constructionColor ? occtColor(*m_constructionColor) : kConstructionColor;
  const Quantity_Color own = customConstrainedStroke(look) ? occtColor(m_constrainedLook.color)
                             : look.reference              ? kReferenceColor
                             : look.construction           ? (look.constrained ? fixed : construction)
                             : look.centerline  ? (m_backgroundDark ? kCenterlineColorDark : kCenterlineColor)
                             : look.constrained ? fixed
                                                : kSketchColor;
  // Pale outside the active component (mitcad#420); a little lighter when
  // shown only for a command (mitcad#546).
  return drawnInactive(object) ? inactiveColor(own, m_paper)
         : look.temporary      ? inactiveColor(own, m_paper, kTemporaryFade)
                               : own;
}

void OcctViewer::styleSketchEntity(const occ::handle<AIS_Shape>& object, const SketchEntityLook& look) const {
  if (look.point) {
    // A point without its marker (Show points off, mitcad#1705) stays in
    // the scene, so that the view still detects it under the pointer (the
    // overlay paints its hover ball) and picks it; a selected one gets its
    // ball as before (setHighlights).
    setPointImage(object, sketchPointImage(object, look, false));
    return;
  }
  // Its pattern laid on the curve (mitcad#3076), the pieces solid; the
  // custom style's width for a fully constrained curve (mitcad#3201).
  applySketchCurveStyle(object, sketchCurveStyle(object, look, false));
}

void OcctViewer::redisplaySketchEntity(const occ::handle<AIS_Shape>& object) {
  m_context->Redisplay(object, false);
  if (const auto entity = occ::handle<SketchEntityShape>::DownCast(object); !entity.IsNull()) {
    entity->redraw();
  }
}

OcctViewer::SketchCurveStyle OcctViewer::sketchCurveStyle(const occ::handle<AIS_Shape>& object,
                                                          const SketchEntityLook& look, bool through) const {
  // The curve's own line type; its copy through the bodies dashed where
  // the curve is solid (a centre line keeps its dash-dot).
  const Aspect_TypeOfLine own = sketchLineType(look.construction, look.centerline);
  SketchCurveStyle style;
  style.color = sketchCurveColor(object, look);
  style.width = sketchCurveWidth(look, through ? kSketchThroughWidth : kSketchLineWidth);
  style.dash = sketchDashOf(through && own == Aspect_TOL_SOLID ? Aspect_TOL_DASH : own);
  // As setSketchDash lays it.
  const double periodPixels = kSketchDashPeriodPixels * lineRatio();
  style.inset = m_wideLineQuads && style.width > 1.0 ? 0.5 * style.width / periodPixels : 0.0;
  style.period = m_sketchDashPeriod;
  style.through = through;
  return style;
}

void OcctViewer::applySketchCurveStyle(const occ::handle<AIS_Shape>& object, const SketchCurveStyle& style) {
  setEdgeStyle(object, style.color, style.width);
  if (const occ::handle<SketchDashLines> lines = occ::handle<SketchDashLines>::DownCast(object); !lines.IsNull()) {
    lines->setDash(style.dash, style.inset);
    lines->setPeriod(style.period);
  }
  if (style.through) {
    setLineOpacity(object, kSketchThroughOpacity);
  }
}

void OcctViewer::setSketchDash(const occ::handle<AIS_Shape>& object, SketchDash dash, double width) const {
  const occ::handle<SketchDashLines> lines = occ::handle<SketchDashLines>::DownCast(object);
  if (lines.IsNull()) {
    return;
  }
  // Where the view draws wide lines as quads (a core profile, OCCT patch
  // 1840), each piece reaches half the width beyond its ends: laid short by
  // as much.
  const double periodPixels = kSketchDashPeriodPixels * lineRatio();
  lines->setDash(dash, m_wideLineQuads && width > 1.0 ? 0.5 * width / periodPixels : 0.0);
  lines->setPeriod(m_sketchDashPeriod);
}

OcctViewer::SketchThroughStyle OcctViewer::sketchThroughStyle(const occ::handle<AIS_Shape>& object,
                                                              const SketchEntityLook& look) const {
  // What styleSketchThrough gives the copy, from the same inputs.
  if (look.point) {
    SketchThroughStyle style;
    style.image = sketchPointImage(object, look, true).get();
    return style;
  }
  return sketchThroughStyleOf(sketchCurveStyle(object, look, true));
}

OcctViewer::SketchThroughStyle OcctViewer::sketchThroughStyleOf(const SketchCurveStyle& curve) const {
  // A curve's copy: the style sketchCurveStyle finds for it (its colour,
  // its width through the bodies, dashed where the curve is solid, the
  // view's period), with the line ratio and the quads it was laid for.
  SketchThroughStyle style;
  style.red = curve.color.Red();
  style.green = curve.color.Green();
  style.blue = curve.color.Blue();
  style.width = curve.width;
  style.dash = static_cast<int>(curve.dash);
  style.period = curve.period;
  style.ratio = lineRatio();
  style.quads = m_wideLineQuads;
  return style;
}

void OcctViewer::styleSketchThrough(const occ::handle<AIS_Shape>& through, const occ::handle<AIS_Shape>& object,
                                    const SketchEntityLook& look) const {
  if (look.point) {
    // The marker's own image faint (kSketchThroughOpacity), shared per look.
    setPointImage(through, sketchPointImage(object, look, true));
    return;
  }
  // The curve's colour, dashed (a centre line keeps its
  // dash-dot), faint (kSketchThroughOpacity), blended in place; the
  // pattern laid on the curve as the curve's own (mitcad#3076); a fully
  // constrained curve's in the custom style's colour and width
  // (mitcad#3201).
  applySketchCurveStyle(through, sketchCurveStyle(object, look, true));
}

void OcctViewer::setSketchThrough(const QString& sketch) {
  if (sketch == m_throughSketch) {
    return;
  }
  const QString before = m_throughSketch;
  m_throughSketch = sketch;
  // Timed with MITCAD_LOG_TIMING (mitcad#5335): sketch mode's entry went
  // through each of a dense drawing's entities here. Only the entities of
  // the sketches drawn through the bodies before and not now, or now and
  // not before, change (sketchDrawnThrough); a copy's style does not
  // depend on which sketch is edited (sketchThroughStyle). Entering the
  // only shown sketch changes none.
  ScopedTiming timing("sketch through");
  m_sketchThroughRestyled = 0;
  const auto drawnThrough = [this](const QString& through, const QString& owner) {
    return through.isEmpty() ? m_sketchesThroughBodies : owner == through;
  };
  int updated = 0;
  for (const occ::handle<AIS_Shape>& object : m_sketchEntities) {
    const auto info = m_pickInfo.find(object.get());
    if (info != m_pickInfo.end() &&
        drawnThrough(before, info->second.item.owner) == drawnThrough(sketch, info->second.item.owner)) {
      continue;
    }
    const auto look = m_sketchEntityLooks.find(object.get());
    if (look != m_sketchEntityLooks.end()) {
      updateSketchThrough(object, look->second);
      ++updated;
    }
  }
  timing.setDetail(QStringLiteral("%1 entities, %2 updated, %3 copies computed again")
                       .arg(static_cast<qulonglong>(m_sketchEntities.size()))
                       .arg(updated)
                       .arg(m_sketchThroughRestyled));
  updateProfilesThrough(); // none in sketch mode (mitcad#1931)
  // The constrained curves' line counts their copies: gone through again
  // only when a copy changed.
  logSketchThrough(updated > 0);
  sceneChanged();
}

void OcctViewer::setSketchesThroughBodies(bool on) {
  if (on == m_sketchesThroughBodies) {
    return;
  }
  m_sketchesThroughBodies = on;
  for (const occ::handle<AIS_Shape>& object : m_sketchEntities) {
    const auto look = m_sketchEntityLooks.find(object.get());
    if (look != m_sketchEntityLooks.end()) {
      updateSketchThrough(object, look->second);
    }
  }
  updateProfilesThrough();
  logSketchThrough();
  sceneChanged();
}

bool OcctViewer::sketchDrawnThrough(const QString& sketch) const {
  if (!m_throughSketch.isEmpty()) {
    return sketch == m_throughSketch; // sketch mode: the edited sketch only (mitcad#1762)
  }
  return m_sketchesThroughBodies; // every shown sketch (mitcad#1931)
}

void OcctViewer::updateProfileThrough(const ProfileKey& key, const occ::handle<AIS_Shape>& profile) {
  // Outside sketch mode, and not while an input takes profiles: then the
  // regions themselves are drawn through the bodies (setProfilesFirst).
  const bool wanted = m_sketchesThroughBodies && m_throughSketch.isEmpty() && !m_profilesFirst && !profile.IsNull();
  auto existing = m_profileThrough.find(key);
  if (existing != m_profileThrough.end() && (!wanted || !existing->second->Shape().IsEqual(profile->Shape()))) {
    m_context->Remove(existing->second, false);
    m_profileThrough.erase(existing);
    existing = m_profileThrough.end();
  }
  if (!wanted) {
    return;
  }
  // Half the profile's own opacity (a pale one's too), as the curves'
  // copies are half of theirs, blended in place as they are; its boundary
  // is the curves' copies. In the profile's fill (Profile fill, mitcad#4496).
  const double opacity = kSketchThroughOpacity * (1.0 - profile->Transparency());
  occ::handle<AIS_Shape> through;
  const bool made = existing == m_profileThrough.end();
  if (made) {
    through = new AIS_Shape(profile->Shape());
    through->Attributes()->SetFaceBoundaryDraw(false);
  } else {
    through = existing->second;
  }
  const Quantity_Color fill = occtColor(m_profileFillLook.fill());
  Quantity_Color drawn;
  through->Color(drawn);
  if (made || !through->HasColor() || !drawn.IsEqual(fill)) {
    through->SetColor(fill);
  }
  through->SetTransparency(1.0 - opacity);
  through->Attributes()->ShadingAspect()->Aspect()->SetAlphaMode(Graphic3d_AlphaMode_MaskBlend, 0.01f);
  if (made) {
    display(through, AIS_Shaded, PickInfo(), false);
    m_context->SetZLayer(through, m_sketchThroughLayer);
    m_profileThrough[key] = through;
  } else {
    m_context->Redisplay(through, false);
  }
}

void OcctViewer::updateProfilesThrough() {
  for (auto it = m_profileThrough.begin(); it != m_profileThrough.end();) {
    if (m_profiles.count(it->first) == 0) {
      m_context->Remove(it->second, false);
      it = m_profileThrough.erase(it);
    } else {
      ++it;
    }
  }
  for (const auto& [key, profile] : m_profiles) {
    updateProfileThrough(key, profile);
  }
}

bool OcctViewer::sketchThroughWanted(const occ::handle<AIS_Shape>& object, const SketchEntityLook& look) const {
  const auto info = m_pickInfo.find(object.get());
  return !look.hidden && info != m_pickInfo.end() && sketchDrawnThrough(info->second.item.owner);
}

void OcctViewer::updateSketchThrough(const occ::handle<AIS_Shape>& object, const SketchEntityLook& look) {
  const bool wanted = sketchThroughWanted(object, look);
  const auto existing = m_sketchEntityThrough.find(object.get());
  if (!wanted) {
    if (existing != m_sketchEntityThrough.end()) {
      m_sketchBatches->remove(existing->second.get());
      m_sketchEntityThrough.erase(existing);
      m_sketchThroughStyles.erase(object.get());
    }
    return;
  }
  const SketchThroughStyle style = sketchThroughStyle(object, look);
  if (existing != m_sketchEntityThrough.end()) {
    // Computed again only when its style changed (mitcad#4966).
    const auto given = m_sketchThroughStyles.find(object.get());
    if (given != m_sketchThroughStyles.end() && given->second == style) {
      return;
    }
    styleSketchThrough(existing->second, object, look);
    m_sketchThroughStyles[object.get()] = style;
    // Drawn by its batch only (mitcad#5257): what it draws taken again.
    if (const auto copy = occ::handle<SketchEntityShape>::DownCast(existing->second); !copy.IsNull()) {
      copy->redraw();
    }
    ++m_sketchThroughRestyled;
    return;
  }
  // The entity's own edge, with the polygons it was given (one shape,
  // drawn from that polyline, never meshed by its size); a curve's dashes
  // laid on it (mitcad#3076).
  const occ::handle<SketchEntityShape> through =
      look.point ? occ::handle<SketchEntityShape>(new SketchEntityShape(object->Shape()))
                 : occ::handle<SketchEntityShape>(new SketchDashLines(object->Shape()));
  through->Attributes()->SetAutoTriangulation(false);
  styleSketchThrough(through, object, look);
  through->SetZLayer(m_sketchThroughLayer); // made in its layer (mitcad#4966)
  // Not displayed itself, nor picked (mitcad#5257): the batch of the
  // copies' layer draws it with the others.
  m_sketchBatches->add(through, m_sketchThroughLayer);
  m_sketchEntityThrough[object.get()] = through;
  m_sketchThroughStyles[object.get()] = style;
}

void OcctViewer::removeSketchThrough(const AIS_InteractiveObject* object) {
  const auto through = m_sketchEntityThrough.find(object);
  if (through != m_sketchEntityThrough.end()) {
    m_sketchBatches->remove(through->second.get()); // never displayed itself (mitcad#5257)
    m_sketchEntityThrough.erase(through);
  }
  m_sketchThroughStyles.erase(object);
}

void OcctViewer::logSketchThrough(bool constrainedCurves) {
  int curves = 0;
  int points = 0;
  // None is counted while no sketch is edited (mitcad#5495: a dense
  // drawing's 27 621 copies were gone through for a line without them).
  if (!m_throughSketch.isEmpty()) {
    for (const auto& [object, through] : m_sketchEntityThrough) {
      const auto look = m_sketchEntityLooks.find(object);
      const auto info = m_pickInfo.find(object);
      // The edited sketch's only (other sketches' copies are logged by
      // logSketchesThrough, mitcad#1931).
      if (look != m_sketchEntityLooks.end() && info != m_pickInfo.end() &&
          info->second.item.owner == m_throughSketch) {
        ++(look->second.point ? points : curves);
      }
    }
  }
  const QString line = m_throughSketch.isEmpty()
                           ? QStringLiteral("none")
                           : QStringLiteral("%1 %2 curve(s), %3 point(s), dimmed, curves dashed")
                                 .arg(m_throughSketch)
                                 .arg(curves)
                                 .arg(points);
  if (line != m_loggedSketchThrough) {
    m_loggedSketchThrough = line;
    qDebug().noquote() << QStringLiteral("Sketch through the bodies: %1").arg(line);
  }
  logSketchesThrough();
  if (constrainedCurves) {
    logConstrainedCurves(); // their copies through the bodies (mitcad#3201)
  }
}

void OcctViewer::logSketchesThrough() {
  QString line;
  if (!m_sketchesThroughBodies) {
    line = QStringLiteral("off");
  } else if (!m_throughSketch.isEmpty()) {
    line = QStringLiteral("the edited sketch only");
  } else {
    // Per sketch, in uid order: its curves, points and profiles drawn
    // through, with the profiles' regions.
    struct Counts {
      int curves = 0;
      int points = 0;
      QStringList regions;
    };
    std::map<QString, Counts> counts;
    for (const auto& [object, through] : m_sketchEntityThrough) {
      const auto look = m_sketchEntityLooks.find(object);
      const auto info = m_pickInfo.find(object);
      if (look != m_sketchEntityLooks.end() && info != m_pickInfo.end()) {
        Counts& sketch = counts[info->second.item.owner];
        ++(look->second.point ? sketch.points : sketch.curves);
      }
    }
    for (const auto& [key, through] : m_profileThrough) {
      counts[QString::fromStdString(key.first)].regions << QString::fromStdString(key.second);
    }
    QStringList parts;
    for (const auto& [sketch, shown] : counts) {
      QString part = QStringLiteral("%1 %2 curve(s), %3 point(s), %4 profile(s)")
                         .arg(sketch)
                         .arg(shown.curves)
                         .arg(shown.points)
                         .arg(shown.regions.size());
      if (!shown.regions.isEmpty()) {
        part += QStringLiteral(" [%1]").arg(shown.regions.join(QStringLiteral(", ")));
      }
      parts << part;
    }
    line = parts.isEmpty() ? QStringLiteral("none")
                           : parts.join(QStringLiteral("; ")) +
                                 QStringLiteral("; dimmed, curves dashed, profiles faint");
  }
  if (line != m_loggedSketchesThrough) {
    m_loggedSketchesThrough = line;
    qDebug().noquote() << QStringLiteral("Sketches through the bodies: %1").arg(line);
  }
}

Aspect_TypeOfLine OcctViewer::sketchCurveLineType(const SelectionItem& item) const {
  // The shown entity of the same sketch and id, in the item's occurrence
  // (the key setSketchEntities shows it under), else in any.
  const auto drawn = [this](const occ::handle<AIS_Shape>& object) {
    const auto look = m_sketchEntityLooks.find(object.get());
    return look == m_sketchEntityLooks.end() ? Aspect_TOL_SOLID
                                             : sketchLineType(look->second.construction, look->second.centerline);
  };
  const QString prefix = QStringLiteral("%1/%2@").arg(item.owner, item.name);
  const auto exact = m_sketchEntityKeys.find(prefix + item.occurrence);
  if (exact != m_sketchEntityKeys.end()) {
    return drawn(exact->second.second);
  }
  const auto any = firstSketchEntityKey(prefix);
  return any == m_sketchEntityKeys.end() ? Aspect_TOL_SOLID : drawn(any->second.second);
}

OcctViewer::SketchEntityKeys::const_iterator OcctViewer::firstSketchEntityKey(const QString& prefix) const {
  // The least such key (mitcad#5392): the one the ordered map these keys
  // were kept in before found first.
  auto first = m_sketchEntityKeys.end();
  for (auto entry = m_sketchEntityKeys.begin(); entry != m_sketchEntityKeys.end(); ++entry) {
    if (entry->first.startsWith(prefix) && (first == m_sketchEntityKeys.end() || entry->first < first->first)) {
      first = entry;
    }
  }
  return first;
}

std::vector<Aspect_TypeOfLine> OcctViewer::sketchHighlightLines(const std::vector<HighlightDisplay>& highlights) const {
  // The highlights setHighlights draws as sketch curves: a feature's input
  // lines keep their own look.
  std::vector<Aspect_TypeOfLine> lines;
  for (const HighlightDisplay& highlight : highlights) {
    if (!highlight.shape.IsNull() && !highlight.inputLines && highlight.item.kind == SelectKind::SketchCurve) {
      lines.push_back(sketchCurveLineType(highlight.item));
    }
  }
  return lines;
}

void OcctViewer::refreshSketchHighlightLines() {
  // X on a selected line (sketch.construction) changes the curve under its
  // highlight; the highlight follows at once.
  if (sketchHighlightLines(m_shownHighlights) != m_sketchHighlightLines) {
    setHighlights(m_shownHighlights);
  }
}

bool OcctViewer::hasSketchHalo(const SketchEntityLook& look) const {
  // None under a curve in the custom style (mitcad#3201): its colour is the
  // user's, not the background's.
  return !look.point && !look.reference && (look.constrained || (look.centerline && !look.construction)) &&
         (m_backgroundDark || look.darkFace) && !customConstrainedStroke(look);
}

bool OcctViewer::customConstrainedStroke(const SketchEntityLook& look) const {
  return m_constrainedLook.custom && look.constrained && !look.point && !look.reference;
}

double OcctViewer::sketchCurveWidth(const SketchEntityLook& look, double plain) const {
  // A projected curve at Projected line width (mitcad#4536), its copy
  // through the bodies too; Thin is the plain width.
  const double logical = customConstrainedStroke(look) ? constrainedCurveWidth(m_constrainedLook.width)
                         : projectedStroke(look)       ? projectedCurveWidth(m_projectedWidth)
                                                       : plain;
  return logical * lineRatio();
}

bool OcctViewer::projectedStroke(const SketchEntityLook& look) {
  return look.reference && !look.point;
}

double OcctViewer::projectedStrokeWidth() const {
  return projectedCurveWidth(m_projectedWidth) * lineRatio();
}

const OcctViewer::SketchEntityLook* OcctViewer::shownSketchEntityLook(const SelectionItem& item) const {
  // The shown entity of the same sketch and id, in the item's occurrence
  // (the key setSketchEntities shows it under), else in any.
  const auto drawn = [this](const occ::handle<AIS_Shape>& object) -> const SketchEntityLook* {
    const auto look = m_sketchEntityLooks.find(object.get());
    return look == m_sketchEntityLooks.end() ? nullptr : &look->second;
  };
  const QString prefix = QStringLiteral("%1/%2@").arg(item.owner, item.name);
  const auto exact = m_sketchEntityKeys.find(prefix + item.occurrence);
  if (exact != m_sketchEntityKeys.end()) {
    return drawn(exact->second.second);
  }
  const auto any = firstSketchEntityKey(prefix);
  return any == m_sketchEntityKeys.end() ? nullptr : drawn(any->second.second);
}

double OcctViewer::sketchCurveHighlightWidth(const SelectionItem& item) const {
  // A projected curve wider than the selection's lines (Thick over a Thin
  // Selected line width) gets a highlight as wide as itself, so that none
  // of it shows beside the highlight (mitcad#4536).
  const double edge = highlightEdgeWidth();
  const SketchEntityLook* look = shownSketchEntityLook(item);
  return look != nullptr && projectedStroke(*look) ? std::max(edge, projectedStrokeWidth()) : edge;
}

const occ::handle<Prs3d_Drawer>& OcctViewer::projectedHoverStyle(const QColor& color) {
  auto style = m_projectedHovers.find(color.rgb());
  if (style == m_projectedHovers.end()) {
    // As the view's hover style, in its colour (or the one put in its
    // place, readableHoverStyle), the lines as wide as the curve.
    occ::handle<Prs3d_Drawer> look = new Prs3d_Drawer();
    look->SetLink(m_context->HighlightStyle(Prs3d_TypeOfHighlight_Dynamic));
    look->SetOwnLineAspects();
    style = m_projectedHovers.emplace(color.rgb(), look).first;
  }
  setHighlightStyle(style->second, occtColor(color), kHoverTransparency,
                    std::max(highlightEdgeWidth(), projectedStrokeWidth()), highlightBoundaryWidth());
  return style->second;
}

void OcctViewer::setProjectedLineWidth(ProjectedLineWidth width) {
  if (width == m_projectedWidth) {
    return;
  }
  m_projectedWidth = width;
  // The projected curves restyled in place (their picks, hover and
  // selection stay), their copies through the bodies restyled.
  bool restyled = false;
  for (const occ::handle<AIS_Shape>& object : m_sketchEntities) {
    const auto entity = m_sketchEntityLooks.find(object.get());
    if (entity == m_sketchEntityLooks.end() || !projectedStroke(entity->second)) {
      continue;
    }
    styleSketchEntity(object, entity->second);
    redisplaySketchEntity(object);
    updateSketchThrough(object, entity->second);
    restyled = true;
  }
  updateReadableHovers(); // a hover over one as wide as the curve now
  if (restyled && !m_shownHighlights.empty()) {
    setHighlights(m_shownHighlights); // and a highlight over one
  }
  logProjectedCurves();
  if (restyled) {
    sceneChanged();
  }
}

void OcctViewer::logProjectedCurves(const std::vector<occ::handle<AIS_Shape>>* projected) {
  // The projected curves and their copies through the bodies; the first
  // one's line and its copy's as OCCT draws them.
  int curves = 0;
  int through = 0;
  QString line;
  QString throughLine;
  const auto drawnWidth = [](const occ::handle<AIS_Shape>& object) {
    const occ::handle<Prs3d_LineAspect>& aspect = object->Attributes()->WireAspect();
    return aspect.IsNull() ? QStringLiteral("?") : QString::number(static_cast<double>(aspect->Aspect()->Width()));
  };
  for (const occ::handle<AIS_Shape>& object : projected != nullptr ? *projected : m_sketchEntities) {
    const auto look = m_sketchEntityLooks.find(object.get());
    if (look == m_sketchEntityLooks.end() || !projectedStroke(look->second)) {
      continue;
    }
    if (curves++ == 0) {
      line = QStringLiteral("%1 px (%2 x ratio %3)")
                 .arg(drawnWidth(object))
                 .arg(projectedCurveWidth(m_projectedWidth))
                 .arg(lineRatio());
    }
    const auto copy = m_sketchEntityThrough.find(object.get());
    if (copy != m_sketchEntityThrough.end() && through++ == 0) {
      throughLine = drawnWidth(copy->second);
    }
  }
  QString text = QStringLiteral("line width %1; ").arg(projectedLineWidthId(m_projectedWidth));
  if (curves == 0) {
    text += QStringLiteral("none");
  } else {
    text += QStringLiteral("%1 curves %2, ").arg(curves).arg(line);
    text += through == 0 ? QStringLiteral("none through")
                         : QStringLiteral("%1 through %2 px").arg(through).arg(throughLine);
    text += QStringLiteral("; highlight %1 px").arg(std::max(highlightEdgeWidth(), projectedStrokeWidth()));
  }
  if (text != m_loggedProjectedCurves) {
    m_loggedProjectedCurves = text;
    qDebug().noquote() << QStringLiteral("Sketch projected curves: %1").arg(text);
  }
}

void OcctViewer::setConstrainedCurveLook(const ConstrainedCurveLook& look) {
  if (look == m_constrainedLook) {
    return;
  }
  m_constrainedLook = look;
  // The fully constrained curves restyled in place (their picks, hover and
  // selection stay), their outlines made or taken away, their copies
  // through the bodies restyled.
  bool restyled = false;
  for (const occ::handle<AIS_Shape>& object : m_sketchEntities) {
    const auto entity = m_sketchEntityLooks.find(object.get());
    if (entity == m_sketchEntityLooks.end() || entity->second.point || !entity->second.constrained) {
      continue;
    }
    styleSketchEntity(object, entity->second);
    redisplaySketchEntity(object);
    updateSketchThrough(object, entity->second);
    updateSketchHalo(object, entity->second);
    restyled = true;
  }
  updateReadableHovers(); // a command input's hover against their colours now (mitcad#3180)
  logSketchHalos();       // and the constrained curves (logConstrainedCurves)
  logSketchThrough();
  if (restyled) {
    sceneChanged();
  }
}

void OcctViewer::setPlaneColor(const std::optional<QColor>& color) {
  const bool same = color.has_value() == m_planeColor.has_value() && (!color || color->rgb() == m_planeColor->rgb());
  if (same) {
    return;
  }
  m_planeColor = color;
  // The planes restyled in place: their picks, hover and selection stay,
  // the pale ones of an inactive component stay pale.
  bool restyled = false;
  for (const occ::handle<AIS_Shape>& datum : m_datums) {
    const auto info = m_pickInfo.find(datum.get());
    if (info == m_pickInfo.end() || info->second.item.kind != SelectKind::Plane) {
      continue;
    }
    styleDatum(datum, info->second.item.kind, info->second.item.owner);
    m_context->Redisplay(datum, false);
    restyled = true;
  }
  // The hovered plane's mark made again against the new fill.
  if (!m_planeHoverSource.IsNull()) {
    m_context->Remove(m_planeHoverCue, false);
    m_planeHoverCue.Nullify();
    m_planeHoverSource.Nullify();
    updatePlaneHoverCue();
  }
  updateReadableHovers(); // a command input's hover against the new fill (mitcad#3180)
  logPlaneColor();
  if (restyled) {
    sceneChanged();
  }
}

void OcctViewer::setConstructionCurveColor(const std::optional<QColor>& color) {
  const bool same = color.has_value() == m_constructionColor.has_value() &&
                    (!color || color->rgb() == m_constructionColor->rgb());
  if (same) {
    return;
  }
  m_constructionColor = color;
  // The free construction curves restyled in place (their picks, hover and
  // selection stay), their copies through the bodies with them; fully
  // constrained and projected ones keep their colours.
  bool restyled = false;
  for (const occ::handle<AIS_Shape>& object : m_sketchEntities) {
    const auto entity = m_sketchEntityLooks.find(object.get());
    if (entity == m_sketchEntityLooks.end() || entity->second.point || !entity->second.construction ||
        entity->second.constrained || entity->second.reference) {
      continue;
    }
    styleSketchEntity(object, entity->second);
    redisplaySketchEntity(object);
    updateSketchThrough(object, entity->second);
    restyled = true;
  }
  // The sketch cursor's construction badge in the new colour.
  if (m_sketchInput) {
    updateCursor(true);
  }
  updateReadableHovers(); // a command input's hover against their colour now (mitcad#3180)
  logSketchHalos();       // and the construction curves (logConstrainedCurves)
  logSketchThrough();
  if (restyled) {
    sceneChanged();
  }
}

void OcctViewer::logPlaneColor() {
  int planes = 0;
  QString drawn;
  for (const occ::handle<AIS_Shape>& datum : m_datums) {
    const auto info = m_pickInfo.find(datum.get());
    if (info == m_pickInfo.end() || info->second.item.kind != SelectKind::Plane) {
      continue;
    }
    ++planes;
    if (!drawn.isEmpty() || drawnInactive(datum)) {
      continue;
    }
    Quantity_Color fill;
    datum->Color(fill);
    drawn = qtColor(fill).name();
    const occ::handle<Prs3d_LineAspect>& outline = datum->Attributes()->FaceBoundaryAspect();
    if (!outline.IsNull() && m_planeColor) {
      drawn += QStringLiteral(" outlined %1").arg(qtColor(outline->Aspect()->Color()).name());
    }
  }
  const QString text = QStringLiteral("%1, %2 planes%3")
                           .arg(describeChosenColor(m_planeColor))
                           .arg(planes)
                           .arg(drawn.isEmpty() ? QString() : QStringLiteral(" in %1").arg(drawn));
  if (text != m_loggedPlaneColor) {
    m_loggedPlaneColor = text;
    qDebug().noquote() << QStringLiteral("View plane color: %1").arg(text);
  }
}

void OcctViewer::setProfileFillLook(const ProfileFillLook& look) {
  if (look == m_profileFillLook) {
    return;
  }
  m_profileFillLook = look;
  // The regions restyled in place (their picks, hover and selection stay;
  // an unfilled one stays without fill, a pale one paler than the fill),
  // their copies through the bodies with them.
  for (const auto& [key, profile] : m_profiles) {
    styleProfile(profile);
    m_context->Redisplay(profile, false);
    updateProfileThrough(key, profile);
  }
  styleProfileHovers(m_hoverColor);
  logProfileFill();
  sceneChanged();
}

void OcctViewer::styleProfileHovers(const QColor& color) {
  // The region's outline in the hover's colour at the highlight's width, as
  // any face's; its fill never more opaque than the regions' own, so that
  // the pointer moving over faint regions does not flash (GitHub
  // mitcad/Mitcad#1507).
  const float transparency = m_profileFillLook.hoverTransparency(kHoverTransparency);
  if (!m_profileHover.IsNull()) {
    setHighlightStyle(m_profileHover, occtColor(color), transparency, highlightEdgeWidth(),
                      highlightBoundaryWidth());
    m_profileHover->SetZLayer(m_profileLayer);
    // Drawn with the whole outline, also where the region's own display
    // leaves its edges to the curves (mitcad#5779).
    m_profileHover->SetDisplayMode(ProfileShape::kWholeOutlineMode);
  }
  if (!m_profileSightHover.IsNull()) {
    setHighlightStyle(m_profileSightHover, occtColor(color), transparency, highlightEdgeWidth(),
                      highlightBoundaryWidth());
    m_profileSightHover->SetDisplayMode(ProfileShape::kWholeOutlineMode);
  }
}

void OcctViewer::logProfileFill() {
  // What the regions are drawn with, read back from them: those in sight
  // and in the active component in the look's colour and transparency.
  const Quantity_Color fill = occtColor(m_profileFillLook.fill());
  const double transparency = m_profileFillLook.transparency();
  int filled = 0;
  int drawnSo = 0;
  int unfilled = 0;
  for (const auto& [key, profile] : m_profiles) {
    if (m_unfilledProfiles.count(profile.get()) != 0) {
      ++unfilled;
      continue;
    }
    if (drawnInactive(profile)) {
      continue; // paler on purpose
    }
    ++filled;
    Quantity_Color drawn;
    profile->Color(drawn);
    if (drawn.IsEqual(fill) && std::abs(profile->Transparency() - transparency) < 1e-6) {
      ++drawnSo;
    }
  }
  // The hover's fill and outline, read back from its style.
  QString hover = QStringLiteral("none");
  if (!m_profileSightHover.IsNull() && !m_profileSightHover->BasicFillAreaAspect().IsNull()) {
    const double opacity = 1.0 - m_profileSightHover->BasicFillAreaAspect()->FrontMaterial().Transparency();
    hover = QStringLiteral("opacity %1 %, outline %2")
                .arg(qRound(opacity * 100.0))
                .arg(qtColor(m_profileSightHover->FaceBoundaryAspect()->Aspect()->Color()).name());
  }
  const QString line = QStringLiteral("%1; drawn: %2 of %3 filled regions, %4 unfilled; hover fill %5")
                           .arg(m_profileFillLook.describe())
                           .arg(drawnSo)
                           .arg(filled)
                           .arg(unfilled)
                           .arg(hover);
  if (line != m_loggedProfileFill) {
    m_loggedProfileFill = line;
    qDebug().noquote() << QStringLiteral("View profile fill: %1").arg(line);
  }
}

void OcctViewer::logConstrainedCurves() {
  // The fully constrained curves, those outlined and those drawn through
  // the bodies; the first one's line and its copy's as OCCT draws them.
  int curves = 0;
  int outlined = 0;
  int through = 0;
  QString line;
  QString throughLine;
  QString fixedConstruction;
  QString freeConstruction;
  const auto drawnLine = [](const occ::handle<AIS_Shape>& object) {
    const occ::handle<Prs3d_LineAspect>& aspect = object->Attributes()->WireAspect();
    if (aspect.IsNull()) {
      return QStringLiteral("? px");
    }
    return QStringLiteral("%1 px in %2")
        .arg(static_cast<double>(aspect->Aspect()->Width()))
        .arg(qtColor(aspect->Aspect()->Color()).name());
  };
  std::vector<occ::handle<AIS_Shape>> projected; // for logProjectedCurves
  for (const occ::handle<AIS_Shape>& object : m_sketchEntities) {
    const auto look = m_sketchEntityLooks.find(object.get());
    if (look == m_sketchEntityLooks.end() || look->second.point || look->second.reference) {
      if (look != m_sketchEntityLooks.end() && projectedStroke(look->second)) {
        projected.push_back(object);
      }
      continue;
    }
    if (look->second.construction) {
      QString& stroke = look->second.constrained ? fixedConstruction : freeConstruction;
      if (stroke.isEmpty()) {
        const auto dashed = occ::handle<SketchDashLines>::DownCast(object);
        stroke = drawnLine(object);
        if (!dashed.IsNull() && dashed->dash() == SketchDash::Dashed) {
          stroke += QStringLiteral(", dashed");
        }
      }
    }
    if (!look->second.constrained) {
      continue;
    }
    if (curves++ == 0) {
      const double logical = customConstrainedStroke(look->second) ? constrainedCurveWidth(m_constrainedLook.width)
                                                                    : kSketchLineWidth;
      const occ::handle<Prs3d_LineAspect>& aspect = object->Attributes()->WireAspect();
      line = aspect.IsNull() ? QStringLiteral("? px")
                             : QStringLiteral("%1 px (%2 x ratio %3) in %4")
                                   .arg(static_cast<double>(aspect->Aspect()->Width()))
                                   .arg(logical)
                                   .arg(lineRatio())
                                   .arg(qtColor(aspect->Aspect()->Color()).name());
    }
    if (m_sketchEntityHalos.count(object.get()) != 0) {
      ++outlined;
    }
    const auto copy = m_sketchEntityThrough.find(object.get());
    if (copy != m_sketchEntityThrough.end()) {
      if (through++ == 0) {
        throughLine = drawnLine(copy->second);
      }
    }
  }
  QString text = m_constrainedLook.describe() + QStringLiteral("; ");
  if (curves == 0) {
    text += QStringLiteral("none");
  } else {
    text += QStringLiteral("%1 curves %2, %3 outlined, ").arg(curves).arg(line).arg(outlined);
    text += through == 0 ? QStringLiteral("none through")
                         : QStringLiteral("%1 through %2").arg(through).arg(throughLine);
  }
  if (!fixedConstruction.isEmpty()) {
    text += QStringLiteral("; constrained construction %1").arg(fixedConstruction);
  }
  if (!freeConstruction.isEmpty()) {
    text += QStringLiteral("; free construction %1").arg(freeConstruction);
  }
  if (text != m_loggedConstrainedCurves) {
    m_loggedConstrainedCurves = text;
    qDebug().noquote() << QStringLiteral("Sketch constrained curves: %1").arg(text);
  }
  logProjectedCurves(&projected); // logged where these are (mitcad#4536)
}

void OcctViewer::updateSketchHalo(const occ::handle<AIS_Shape>& object, const SketchEntityLook& look) {
  const auto found = m_sketchEntityHalos.find(object.get());
  if (!hasSketchHalo(look)) {
    if (found != m_sketchEntityHalos.end()) {
      m_context->Remove(found->second, false);
      m_sketchEntityHalos.erase(found);
    }
    return;
  }
  if (found != m_sketchEntityHalos.end()) {
    styleSketchHalo(found->second, look);
    m_context->Redisplay(found->second, false);
    return;
  }
  // In a layer of its own just before the top layer: at the same depth as
  // the entity, whose line passes OCCT's depth test (less or equal) over it.
  occ::handle<AIS_Shape> halo = new SketchDashLines(object->Shape());
  halo->Attributes()->SetAutoTriangulation(false);
  styleSketchHalo(halo, look);
  display(halo, AIS_WireFrame, PickInfo(), false);
  m_context->SetZLayer(halo, m_sketchHaloLayer);
  m_sketchEntityHalos[object.get()] = halo;
}

void OcctViewer::styleSketchHalo(const occ::handle<AIS_Shape>& halo, const SketchEntityLook& look) const {
  // Keep the gaps of centre lines and construction curves open.
  const double width = kSketchHaloWidth * lineRatio();
  setEdgeStyle(halo, m_backgroundDark ? kSketchHaloDark : kSketchHaloLight, width);
  setSketchDash(halo, sketchDashOf(sketchLineType(look.construction, look.centerline)), width);
}

QColor OcctViewer::sketchHaloColor() const {
  double r = 0.0;
  double g = 0.0;
  double b = 0.0;
  (m_backgroundDark ? kSketchHaloDark : kSketchHaloLight).Values(r, g, b, Quantity_TOC_sRGB);
  return QColor::fromRgbF(static_cast<float>(r), static_cast<float>(g), static_cast<float>(b));
}

void OcctViewer::logSketchHalos() {
  const QString line =
      QStringLiteral("%1 %2")
          .arg(m_sketchEntityHalos.size())
          .arg(m_backgroundDark ? QStringLiteral("dark") : QStringLiteral("light"));
  if (line != m_loggedSketchHalos) {
    m_loggedSketchHalos = line;
    qDebug().noquote() << QStringLiteral("Sketch halos: %1").arg(line);
  }
  logConstrainedCurves(); // their style and outlines (mitcad#3201)
}

void OcctViewer::logSketchLayers() {
  // The order OCCT draws the sketch layers in, read from the viewer: the
  // layers that are not immediate first, in their order in the list, then
  // the immediate ones (the top layer and the points') over them in theirs.
  NCollection_Sequence<int> layers;
  m_viewer->GetAllZLayers(layers);
  QStringList order;
  for (const bool immediate : {false, true}) {
    for (NCollection_Sequence<int>::Iterator it(layers); it.More(); it.Next()) {
      const Graphic3d_ZLayerId layer = it.Value();
      if (m_viewer->ZLayerSettings(layer).IsImmediate() != immediate) {
        continue;
      }
      if (layer == m_sketchHaloLayer) {
        order << QStringLiteral("halos");
      } else if (layer == Graphic3d_ZLayerId_Top) {
        order << QStringLiteral("curves and highlights");
      } else if (layer == m_sketchPointLayer) {
        order << QStringLiteral("points and point highlights");
      }
    }
  }
  // Whether the model's depth still hides the points behind it: the
  // points' layer tests depth and keeps the depth drawn before it.
  const Graphic3d_ZLayerSettings& points = m_viewer->ZLayerSettings(m_sketchPointLayer);
  const bool sceneDepth = points.ToEnableDepthTest() && !points.ToClearDepth();
  const QString line =
      QStringLiteral("%1; points %2 the scene's depth; point highlights %3 the markers")
          .arg(order.join(QStringLiteral(" < ")),
               sceneDepth ? QStringLiteral("keep") : QStringLiteral("lose"),
               kSketchPointHighlightPriority > kSketchPointPriority ? QStringLiteral("over")
                                                                    : QStringLiteral("under"));
  if (line != m_loggedSketchLayers) {
    m_loggedSketchLayers = line;
    qDebug().noquote() << QStringLiteral("Sketch layers: %1").arg(line);
  }
}

void OcctViewer::logSketchPointMarkers() {
  SketchPointMarkers markers;
  for (const occ::handle<AIS_Shape>& object : m_sketchEntities) {
    const auto look = m_sketchEntityLooks.find(object.get());
    if (look != m_sketchEntityLooks.end() && look->second.point) {
      countSketchPointMarker(look->second, markers);
    }
  }
  const QString line = sketchPointMarkerCounts(markers);
  if (line != m_loggedPointMarkers) {
    m_loggedPointMarkers = line;
    qDebug().noquote() << QStringLiteral("Sketch point markers: %1").arg(line);
  }
}

OcctViewer::SketchPointMarkers OcctViewer::sketchPointMarkers(const QString& sketch) const {
  SketchPointMarkers markers;
  for (const occ::handle<AIS_Shape>& object : m_sketchEntities) {
    const auto look = m_sketchEntityLooks.find(object.get());
    const auto info = m_pickInfo.find(object.get());
    if (look == m_sketchEntityLooks.end() || !look->second.point || info == m_pickInfo.end() ||
        info->second.item.owner != sketch) {
      continue;
    }
    countSketchPointMarker(look->second, markers);
  }
  return markers;
}

void OcctViewer::countSketchPointMarker(const SketchEntityLook& look, SketchPointMarkers& markers) const {
  // A centre's marker and a lone point's cross apart (mitcad#3669): Show
  // points off leaves both in sight. A centre hidden with Show center
  // points off (mitcad#4705) counts as hidden.
  if (look.hidden) {
    ++markers.hidden;
  } else if (look.crossed) {
    ++markers.crossed;
  } else if (look.centre) {
    ++markers.centres;
  } else {
    ++markers.drawn;
  }
}

QString OcctViewer::sketchPointMarkerCounts(const SketchPointMarkers& markers) {
  return QStringLiteral("%1 drawn, %2 hidden (centres %3, crosses %4)")
      .arg(markers.drawn)
      .arg(markers.hidden)
      .arg(markers.centres)
      .arg(markers.crossed);
}

bool OcctViewer::sketchPointHidden(const SketchEntityLook& look) const {
  // Only the points on curves (mitcad#3669), of 3D sketches too
  // (mitcad#3625): a centre keeps its marker unless Show center points is
  // off (mitcad#4705), a lone point gets its cross.
  // While an input takes sketch points, all drawn as with Show points on
  // (mitcad#5963).
  using sketch::PointMarkerKind;
  return look.point && sketch::sketchPointMarkerKind(!m_sketchPointsHidden || m_sketchPointsTaken,
                                                     m_sketchCentresShown, look.centre,
                                                     look.lone) == PointMarkerKind::Hidden;
}

bool OcctViewer::sketchPointCrossed(const SketchEntityLook& look) const {
  using sketch::PointMarkerKind;
  return look.point && sketch::sketchPointMarkerKind(!m_sketchPointsHidden || m_sketchPointsTaken,
                                                     m_sketchCentresShown, look.centre,
                                                     look.lone) == PointMarkerKind::Cross;
}

void OcctViewer::setSketchPointsTaken(bool taken) {
  if (taken == m_sketchPointsTaken) {
    return;
  }
  m_sketchPointsTaken = taken;
  qDebug().noquote() << QStringLiteral("Sketch points shown for the input: %1")
                            .arg(taken ? QStringLiteral("on") : QStringLiteral("off"));
  // Restyled in place, as for Show points (their picks, the hover and the
  // selection stay).
  restyleSketchPointMarkers();
}

void OcctViewer::setSketchPointsHidden(bool hidden) {
  if (hidden == m_sketchPointsHidden) {
    return;
  }
  m_sketchPointsHidden = hidden;
  restyleSketchPointMarkers();
}

void OcctViewer::setSketchCentresShown(bool shown) {
  if (shown == m_sketchCentresShown) {
    return;
  }
  m_sketchCentresShown = shown;
  restyleSketchPointMarkers();
}

void OcctViewer::restyleSketchPointMarkers() {
  // The points shown restyled in place: they keep their picks, and the
  // hover and selection on them stay.
  bool restyled = false;
  for (const occ::handle<AIS_Shape>& object : m_sketchEntities) {
    const auto look = m_sketchEntityLooks.find(object.get());
    if (look == m_sketchEntityLooks.end() || !look->second.point) {
      continue;
    }
    const bool pointHidden = sketchPointHidden(look->second);
    const bool pointCrossed = sketchPointCrossed(look->second);
    if (pointHidden == look->second.hidden && pointCrossed == look->second.crossed) {
      continue;
    }
    look->second.hidden = pointHidden;
    look->second.crossed = pointCrossed;
    styleSketchEntity(object, look->second);
    redisplaySketchEntity(object);
    updateSketchThrough(object, look->second); // no faint marker without its marker
    restyled = true;
  }
  logSketchThrough();
  logSketchPointMarkers();
  if (restyled) {
    sceneChanged();
  }
}

void OcctViewer::restyleSketchLines() {
  // The curves, their halos and their copies through the bodies at the
  // device pixel ratio of the screen the view is now on (mitcad#2063).
  bool restyled = false;
  for (const occ::handle<AIS_Shape>& object : m_sketchEntities) {
    const auto look = m_sketchEntityLooks.find(object.get());
    if (look == m_sketchEntityLooks.end() || look->second.point) {
      continue;
    }
    styleSketchEntity(object, look->second);
    redisplaySketchEntity(object);
    updateSketchThrough(object, look->second);
    updateSketchHalo(object, look->second);
    restyled = true;
  }
  logConstrainedCurves(); // at the new ratio (mitcad#3201)
  if (restyled) {
    sceneChanged();
  }
}

void OcctViewer::restyleSketchEntities() {
  // Only fully constrained geometry and centre lines change colour, and
  // every point's marker (mitcad#946: its outline is light on a dark
  // background), which the log does not count apart.
  int constrained = 0;
  int centerlines = 0;
  for (const occ::handle<AIS_Shape>& object : m_sketchEntities) {
    const auto look = m_sketchEntityLooks.find(object.get());
    if (look == m_sketchEntityLooks.end()) {
      continue;
    }
    const bool recoloured = !look->second.reference &&
                            (look->second.constrained || (look->second.centerline && !look->second.construction));
    if (!recoloured && !look->second.point) {
      continue;
    }
    if (recoloured) {
      ++(look->second.centerline ? centerlines : constrained);
    }
    styleSketchEntity(object, look->second);
    redisplaySketchEntity(object);
    updateSketchThrough(object, look->second);
    // Made, restyled or taken away: on a light background only over a
    // dark face (mitcad#2034).
    updateSketchHalo(object, look->second);
  }
  updateReadableHovers(); // against their colours now (mitcad#3180)
  logSketchHalos();
  if (!m_sketchEntities.empty()) {
    qDebug().noquote() << QStringLiteral("Sketch entities recoloured for a %1 background: %2 fully constrained, "
                                         "%3 centre lines")
                              .arg(m_backgroundDark ? QStringLiteral("dark") : QStringLiteral("light"))
                              .arg(constrained)
                              .arg(centerlines);
  }
}

void OcctViewer::setDatums(const std::vector<DatumDisplay>& datums) {
  ScopedTiming timing("display datums");
  timing.setDetail(QStringLiteral("%1 datums").arg(datums.size()));
  // A datum plane's square face (and an axis's edge, an Intersection
  // Curve's polyline) is meshed by its presentation on the UI thread, and
  // no model thread reads it (mitcad#1586): MainWindow::showDatums builds
  // each anew from the datums query's numbers (datumShape, polylineShape).
  // A construction plane the model uses (a sketch's plane, a split's tool)
  // is made by the model's threads from its definition, never this face.
  // A plane's hover mark goes with the plane (mitcad#3231); the hover
  // finds the new one under the pointer again.
  if (!m_planeHoverSource.IsNull()) {
    m_context->Remove(m_planeHoverCue, false);
    m_planeHoverCue.Nullify();
    m_planeHoverSource.Nullify();
    m_loggedPlaneHoverCue = QStringLiteral("none");
    qDebug().noquote() << QStringLiteral("View plane hover cue: none");
  }
  for (const occ::handle<AIS_Shape>& datum : m_datums) {
    remove(datum);
  }
  m_datums.clear();
  m_originPlanes.clear();
  // Those kept at a size on the screen (mitcad#4634), before they are
  // displayed: display() scales them, and their highlights, about these.
  m_screenDatums.clear();
  for (const DatumDisplay& datum : datums) {
    if (datum.keepScreenSize && datum.screenAnchor && !datum.shape.IsNull()) {
      m_screenDatums.insert(datum.uid + QLatin1Char('|') + datum.occurrence, *datum.screenAnchor);
    }
  }
  for (const DatumDisplay& datum : datums) {
    if (datum.shape.IsNull()) {
      continue;
    }
    occ::handle<AIS_Shape> object = new AIS_Shape(datum.shape);
    PickInfo info;
    info.item = {datum.kind, datum.uid, QString(),
                 datum.geometry.isEmpty() ? SelectionItem::kindName(datum.kind) : datum.geometry};
    info.item.occurrence = datum.occurrence;
    // Which of a coordinate system's triad lines (mitcad#5469).
    info.item.frameAxis = datum.axis >= 0 && datum.axis < 3 ? datum.axis : -1;
    // Pale outside the active component (mitcad#420); the root's origin
    // while another component is active always (mitcad#3322).
    markInactive(object, datum.dimmed || isInactiveItem(info.item));
    // The active component's origin at a size on the screen (mitcad#3322):
    // scaled about where its occurrence places it, as the root's is about
    // the design's origin (display).
    // A construction plane or axis kept at a size on the screen
    // (mitcad#4634) likewise, about where it is drawn.
    if ((m_originOnScreen || datum.keepScreenSize) && datum.screenAnchor) {
      object->SetTransformPersistence(new Graphic3d_TransformPers(Graphic3d_TMF_ZoomPers, *datum.screenAnchor));
    }
    int mode = 0;
    if (datum.axis >= 0 && datum.axis < 3) {
      // A coordinate system's triad (mitcad#1775): each axis solid in its
      // colour, as the view cube's.
      // A drawn joint's Z in its side's color (mitcad#4351).
      const ColorRole role = datum.axisRole ? *datum.axisRole
                             : datum.axis == 0 ? ColorRole::AxisX
                             : datum.axis == 1 ? ColorRole::AxisY
                                               : ColorRole::AxisZ;
      const Quantity_Color color = viewRole(role, m_backgroundDark);
      setEdgeStyle(object, drawnInactive(object) ? inactiveColor(color, m_paper) : color, 3.0, Aspect_TOL_SOLID);
      mode = AIS_WireFrame;
    } else {
      // By its uid: an origin axis takes its colour in the Corner style
      // where an occurrence places it too (mitcad#3322).
      mode = styleDatum(object, datum.kind, datum.uid);
    }
    display(object, mode, std::move(info), !datum.dimmed);
    if (datum.overBodies) {
      m_context->SetZLayer(object, Graphic3d_ZLayerId_Topmost); // a drawn joint's frame (mitcad#4351)
    }
    m_datums.push_back(object);
    // The origin's planes a click picks, over the bodies while Create
    // Sketch waits for a plane (mitcad#4299); not the root's drawn pale.
    if (!datum.dimmed && datum.kind == SelectKind::Plane &&
        (datum.uid == QLatin1String("xy") || datum.uid == QLatin1String("xz") || datum.uid == QLatin1String("yz"))) {
      m_originPlanes.push_back(object);
      placeOriginPlane(object);
    }
  }
  updateReadableHovers(); // a command input's hover on them (mitcad#3180)
  logOriginPlanesOver(); // the planes over the bodies now (mitcad#4299)
  logOriginSize(); // its size as drawn now (mitcad#1748)
  logPlaneColor(); // their colour as drawn now (mitcad#4680)
  // For UI tests (mitcad#1642): what of the design's origin is drawn, when
  // that changes.
  const OriginDrawing origin = originDrawing();
  const QString drawn =
      origin.empty() ? QStringLiteral("none")
                     : QStringLiteral("planes %1; axes %2; point %3")
                           .arg(origin.planes.isEmpty() ? QStringLiteral("none") : origin.planes.join(QStringLiteral(", ")),
                                origin.axes.isEmpty() ? QStringLiteral("none") : origin.axes.join(QStringLiteral(", ")),
                                origin.points.isEmpty() ? QStringLiteral("none") : origin.points.join(QStringLiteral(", ")));
  if (drawn != m_loggedOriginDrawing) {
    m_loggedOriginDrawing = drawn;
    qDebug().noquote() << QStringLiteral("View origin drawn: %1").arg(drawn);
  }
  sceneChanged();
}

OcctViewer::OriginDrawing OcctViewer::originDrawing() const {
  // The root's origin datums by their ids (MainWindow's kOriginDatums).
  static const QStringList kOrigin{QStringLiteral("xy"), QStringLiteral("xz"), QStringLiteral("yz"),
                                   QStringLiteral("x"),  QStringLiteral("y"),  QStringLiteral("z"),
                                   QStringLiteral("origin")};
  OriginDrawing drawing;
  // The origin a click picks: the root's, or the active component's where
  // its occurrence places it (mitcad#3322); not the root's drawn pale then,
  // which takes no picks.
  for (const occ::handle<AIS_Shape>& datum : m_datums) {
    const auto info = m_pickInfo.find(datum.get());
    if (info == m_pickInfo.end() || !kOrigin.contains(info->second.item.owner) || !m_context->IsDisplayed(datum)) {
      continue;
    }
    // Displayed with something in it: a presentation shown that is not empty.
    bool drawn = false;
    for (const occ::handle<PrsMgr_Presentation>& presentation : datum->Presentations()) {
      drawn = drawn || (!presentation.IsNull() && presentation->IsDisplayed() && !presentation->IsEmpty());
    }
    if (!drawn) {
      continue;
    }
    const QString& uid = info->second.item.owner;
    switch (info->second.item.kind) {
    case SelectKind::Plane: {
      // Its square filled: the face meshed, which the presentation does here.
      bool meshed = false;
      for (TopExp_Explorer it(datum->Shape(), TopAbs_FACE); it.More(); it.Next()) {
        TopLoc_Location location;
        const occ::handle<Poly_Triangulation>& mesh = BRep_Tool::Triangulation(TopoDS::Face(it.Current()), location);
        meshed = meshed || (!mesh.IsNull() && mesh->NbTriangles() > 0);
      }
      if (meshed) {
        drawing.planes << uid;
      }
      break;
    }
    case SelectKind::Axis:
      drawing.axes << uid;
      break;
    default:
      drawing.points << uid;
      break;
    }
  }
  return drawing;
}

void OcctViewer::setOriginLook(bool onScreen, bool corner) {
  m_originOnScreen = onScreen;
  m_originCorner = corner;
  m_loggedOriginSize.clear(); // logged again as drawn now
}

bool OcctViewer::isOriginItem(const SelectionItem& item) {
  // The root's origin datums by their ids (MainWindow's kOriginDatums).
  static const QStringList kOrigin{QStringLiteral("xy"), QStringLiteral("xz"), QStringLiteral("yz"),
                                   QStringLiteral("x"),  QStringLiteral("y"),  QStringLiteral("z"),
                                   QStringLiteral("origin")};
  return (item.kind == SelectKind::Plane || item.kind == SelectKind::Axis || item.kind == SelectKind::Point) &&
         item.occurrence.isEmpty() && kOrigin.contains(item.owner);
}

std::optional<gp_Pnt> OcctViewer::screenDatumAnchor(const SelectionItem& item) const {
  if ((item.kind != SelectKind::Plane && item.kind != SelectKind::Axis) || m_screenDatums.isEmpty()) {
    return std::nullopt;
  }
  const auto found = m_screenDatums.constFind(item.owner + QLatin1Char('|') + item.occurrence);
  if (found == m_screenDatums.cend()) {
    return std::nullopt;
  }
  return found.value();
}

double OcctViewer::modelPerPixel(const gp_Pnt& at) const {
  const QPointF a = toWidgetF(at);
  const QPointF b = toWidgetF(at.Translated(gp_Vec(viewUp())));
  const double pixels = std::hypot(b.x() - a.x(), b.y() - a.y());
  return pixels > 1e-12 ? 1.0 / pixels : 1.0;
}

void OcctViewer::logOriginSize() {
  if (m_view->Window().IsNull()) {
    return; // not shown yet: logged when the camera rests
  }
  occ::handle<AIS_Shape> plane;
  for (const occ::handle<AIS_Shape>& datum : m_datums) {
    const auto info = m_pickInfo.find(datum.get());
    // The pickable XY: the root's, or the active component's (mitcad#3322).
    if (info != m_pickInfo.end() && info->second.item.kind == SelectKind::Plane &&
        info->second.item.owner == QLatin1String("xy") && m_context->IsDisplayed(datum)) {
      plane = datum;
    }
  }
  QString text;
  if (plane.IsNull()) {
    text = QStringLiteral("none");
  } else {
    int width = 0;
    int height = 0;
    m_view->Window()->Size(width, height);
    if (width <= 0 || height <= 0) {
      return;
    }
    std::vector<gp_Pnt> corners;
    for (TopExp_Explorer it(plane->Shape(), TopAbs_VERTEX); it.More(); it.Next()) {
      corners.push_back(BRep_Tool::Pnt(TopoDS::Vertex(it.Current())));
    }
    // As OpenGl_Structure draws it: the projection after the world-view
    // matrix the persistence makes, if any.
    const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
    const NCollection_Mat4<double>& projection = camera->ProjectionMatrix();
    NCollection_Mat4<double> worldView = camera->OrientationMatrix();
    double unit = 1.0; // mm of the model per unit of the shape
    if (!plane->TransformPersistence().IsNull()) {
      plane->TransformPersistence()->Apply(camera, projection, worldView, width, height);
      // OCCT's zoom persistence: the view's height at the origin's depth
      // per device pixel (the anchor: where the origin is drawn).
      const double focus =
          gp_Vec(camera->Eye(), plane->TransformPersistence()->AnchorPoint()).Dot(gp_Vec(camera->Direction()));
      unit = std::abs(camera->ViewDimensions(focus).Y()) / height;
    }
    const NCollection_Mat4<double> toClip = projection * worldView;
    double across = 0.0; // in the window, logical pixels
    double diagonal = 0.0; // in the shape's units
    std::vector<QPointF> shown;
    for (const gp_Pnt& corner : corners) {
      const NCollection_Vec4<double> clip = toClip * NCollection_Vec4<double>(corner.X(), corner.Y(), corner.Z(), 1.0);
      if (clip.w() <= 0.0) {
        return; // behind the eye: no size to tell
      }
      shown.emplace_back((clip.x() / clip.w() + 1.0) * 0.5 * this->width(),
                         (1.0 - clip.y() / clip.w()) * 0.5 * this->height());
    }
    for (std::size_t i = 0; i < corners.size(); ++i) {
      for (std::size_t j = i + 1; j < corners.size(); ++j) {
        across = std::max(across, std::hypot(shown[i].x() - shown[j].x(), shown[i].y() - shown[j].y()));
        diagonal = std::max(diagonal, corners[i].Distance(corners[j]));
      }
    }
    text = QStringLiteral("%1 size, %2 style; XY %3 mm a side, %4 px across on the screen")
               .arg(m_originOnScreen ? QStringLiteral("screen") : QStringLiteral("model"),
                    m_originCorner ? QStringLiteral("corner") : QStringLiteral("centred"))
               .arg(diagonal / std::sqrt(2.0) * unit, 0, 'f', 3)
               .arg(across, 0, 'f', 1);
  }
  if (text == m_loggedOriginSize) {
    return;
  }
  m_loggedOriginSize = text;
  qDebug().noquote() << QStringLiteral("View origin planes: %1").arg(text);
}

namespace {

// The points of the polylines an object's lines are drawn with (its edges'
// 3D polygons, the copies' for a FineLines), placed as the object is.
std::vector<std::vector<gp_Pnt>> drawnPolylines(const occ::handle<AIS_Shape>& object) {
  std::vector<std::vector<gp_Pnt>> polylines;
  if (object.IsNull()) {
    return polylines;
  }
  TopoDS_Shape shape = object->Shape();
  if (const auto* fine = dynamic_cast<const FineLines<AIS_Shape>*>(object.get()); fine && fine->viewEdges()) {
    shape = fine->viewEdges()->drawn();
  }
  const gp_Trsf placement = object->LocalTransformation();
  for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
    TopLoc_Location location;
    const occ::handle<Poly_Polygon3D>& polygon = BRep_Tool::Polygon3D(TopoDS::Edge(it.Current()), location);
    if (polygon.IsNull()) {
      continue;
    }
    std::vector<gp_Pnt> points;
    const NCollection_Array1<gp_Pnt>& nodes = polygon->Nodes();
    for (int i = nodes.Lower(); i <= nodes.Upper(); ++i) {
      points.push_back(nodes(i).Transformed(location.Transformation()).Transformed(placement));
    }
    polylines.push_back(std::move(points));
  }
  return polylines;
}

// The nearest point to `p` on polylines.
gp_Pnt nearestOn(const std::vector<std::vector<gp_Pnt>>& polylines, const gp_Pnt& p) {
  gp_Pnt nearest = p;
  double best = std::numeric_limits<double>::infinity();
  for (const std::vector<gp_Pnt>& line : polylines) {
    for (std::size_t i = 0; i < line.size(); ++i) {
      const gp_Pnt& a = line[i];
      gp_Pnt on = a;
      if (i + 1 < line.size()) {
        const gp_Vec ab(a, line[i + 1]);
        const double length2 = ab.SquareMagnitude();
        const double t = length2 > 1e-24 ? std::clamp(gp_Vec(a, p).Dot(ab) / length2, 0.0, 1.0) : 0.0;
        on = a.Translated(ab * t);
      }
      const double d = on.Distance(p);
      if (d < best) {
        best = d;
        nearest = on;
      }
    }
  }
  return nearest;
}

} // namespace

OcctViewer::SketchHighlightFit OcctViewer::sketchHighlightFit() const {
  SketchHighlightFit fit;
  for (const occ::handle<AIS_Shape>& highlight : m_highlights) {
    const auto info = m_pickInfo.find(highlight.get());
    if (info == m_pickInfo.end() || info->second.item.kind != SelectKind::SketchCurve) {
      continue;
    }
    const SelectionItem& item = info->second.item;
    const auto curve = std::find_if(m_sketchEntities.begin(), m_sketchEntities.end(), [this, &item](const auto& entity) {
      const auto shown = m_pickInfo.find(entity.get());
      return shown != m_pickInfo.end() && shown->second.item.kind == SelectKind::SketchCurve &&
             shown->second.item.owner == item.owner && shown->second.item.name == item.name &&
             shown->second.item.occurrence == item.occurrence;
    });
    if (curve == m_sketchEntities.end()) {
      continue;
    }
    const std::vector<std::vector<gp_Pnt>> drawn = drawnPolylines(*curve);
    const std::vector<std::vector<gp_Pnt>> highlighted = drawnPolylines(highlight);
    if (drawn.empty() || highlighted.empty()) {
      continue;
    }
    ++fit.curves;
    for (const std::vector<gp_Pnt>& line : highlighted) {
      for (const gp_Pnt& p : line) {
        const gp_Pnt on = nearestOn(drawn, p);
        fit.millimetres = std::max(fit.millimetres, on.Distance(p));
        const QPointF a = toWidgetF(p);
        const QPointF b = toWidgetF(on);
        fit.pixels = std::max(fit.pixels, std::hypot(a.x() - b.x(), a.y() - b.y()));
      }
    }
  }
  return fit;
}

OcctViewer::OwnShapes OcctViewer::ownShapes() const {
  OwnShapes shapes;
  for (const auto& [key, profile] : m_profiles) {
    shapes.profiles.push_back(profile->Shape());
  }
  for (const occ::handle<AIS_Shape>& entity : m_sketchEntities) {
    shapes.sketchEntities.push_back(entity->Shape());
  }
  for (const occ::handle<AIS_Shape>& datum : m_datums) {
    shapes.datums.push_back(datum->Shape());
  }
  return shapes;
}

int OcctViewer::styleDatum(const occ::handle<AIS_Shape>& object, SelectKind kind, const QString& owner) const {
  const bool inactive = drawnInactive(object);
  const auto look = [this, inactive](const Quantity_Color& color) {
    return inactive ? inactiveColor(color, m_paper) : color;
  };
  // The Corner style's origin axes (mitcad#1748): solid lines in the
  // axes' colours from the origin past the planes.
  if (kind == SelectKind::Axis && m_originCorner &&
      (owner == QLatin1String("x") || owner == QLatin1String("y") || owner == QLatin1String("z"))) {
    const ColorRole role = owner == QLatin1String("x")   ? ColorRole::AxisX
                           : owner == QLatin1String("y") ? ColorRole::AxisY
                                                         : ColorRole::AxisZ;
    setEdgeStyle(object, look(viewRole(role, m_backgroundDark)), 2.0, Aspect_TOL_SOLID);
    return AIS_WireFrame;
  }
  switch (kind) {
  case SelectKind::Plane: {
    // In Plane color with its outline drawn from it (mitcad#4680); the
    // DatumPlane fill and the DatumAxis outline without one.
    const Quantity_Color fill = m_planeColor ? occtColor(*m_planeColor) : kPlaneColor;
    const Quantity_Color outline = m_planeColor ? occtColor(planeOutlineColor(*m_planeColor)) : kAxisColor;
    object->SetColor(look(fill));
    object->SetTransparency(inactive ? kInactivePlaneTransparency : 0.75);
    const occ::handle<Prs3d_Drawer>& drawer = object->Attributes();
    drawer->SetFaceBoundaryDraw(true);
    drawer->SetFaceBoundaryAspect(new Prs3d_LineAspect(look(outline), Aspect_TOL_SOLID, 1.0));
    return AIS_Shaded;
  }
  case SelectKind::Axis:
    setEdgeStyle(object, look(kAxisColor), 2.0, Aspect_TOL_DOTDASH);
    return AIS_WireFrame;
  case SelectKind::Feature: // an Intersection Curve's curve (mitcad#1405)
    setEdgeStyle(object, look(kAxisColor), 2.0, Aspect_TOL_SOLID);
    return AIS_WireFrame;
  default:
    setPointStyle(object, look(kAxisColor), Aspect_TOM_BALL, 1.5);
    return AIS_WireFrame;
  }
}

void OcctViewer::styleProfile(const occ::handle<AIS_Shape>& profile) const {
  const bool inactive = drawnInactive(profile);
  // Outside its sketch's outline set (a hole's disc, mitcad#2194): its
  // outline only; the hover's and the selection's own styles still fill it.
  const bool unfilled = m_unfilledProfiles.count(profile.get()) != 0;
  // In Profile fill's colour and opacity (mitcad#4496; the ProfileFill
  // role at 0.6 by default), paler in proportion outside the active
  // component.
  const Quantity_Color fill = occtColor(m_profileFillLook.fill());
  Quantity_Color drawn;
  profile->Color(drawn);
  if (!profile->HasColor() || !drawn.IsEqual(fill)) {
    profile->SetColor(fill);
  }
  profile->SetTransparency(unfilled   ? 1.0
                           : inactive ? m_profileFillLook.paleTransparency(kInactiveProfileTransparency)
                                      : m_profileFillLook.transparency());
  profile->Attributes()->SetFaceBoundaryAspect(new Prs3d_LineAspect(
      inactive ? inactiveColor(kSketchColor, m_paper) : kSketchColor, Aspect_TOL_SOLID, 2.0));
}

Graphic3d_ZLayerId OcctViewer::profileHighlightLayer() const {
  return m_profilesFirst ? m_profileLayer : Graphic3d_ZLayerId_Top;
}

void OcctViewer::placeProfile(const occ::handle<AIS_Shape>& profile) {
  // Its hover in the regions' layer too, else in the top layer as OCCT's
  // own (which a body in front hides); either with a fill no more opaque
  // than the regions' (mitcad#4496).
  profile->SetDynamicHilightAttributes(m_profilesFirst ? m_profileHover : m_profileSightHover);
  const Graphic3d_ZLayerId layer = m_profilesFirst ? m_profileLayer : Graphic3d_ZLayerId_Default;
  if (profile->ZLayer() != layer) {
    m_context->SetZLayer(profile, layer);
  }
}

void OcctViewer::setProfilesFirst(bool on) {
  if (on == m_profilesFirst) {
    return;
  }
  m_profilesFirst = on;
  for (const auto& [key, profile] : m_profiles) {
    placeProfile(profile);
  }
  for (const occ::handle<AIS_Shape>& highlight : m_profileHighlights) {
    m_context->SetZLayer(highlight, profileHighlightLayer());
  }
  // The regions themselves are drawn through the bodies meanwhile: no
  // faint copies of them (mitcad#1931).
  updateProfilesThrough();
  logSketchThrough();
  // Their whole outlines meanwhile, as the bodies may hide their curves;
  // afterwards the curves draw their edges again (mitcad#5779).
  coverProfileOutlinesOf(nullptr);
  // The hover drawn before belongs to the old layer.
  m_context->ClearDetected(false);
  qDebug().noquote() << QStringLiteral("View profiles first: %1")
                            .arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  sceneChanged();
}

void OcctViewer::coverProfileOutlines(const std::vector<std::pair<occ::handle<AIS_Shape>, QString>>& profiles,
                                      bool redisplay) {
  if (profiles.empty()) {
    return;
  }
  ScopedTiming timing("profile outlines");
  // The shown curves of the regions' sketches, but construction and centre
  // lines (dashed, and no region's edge) and points; none while an input
  // takes profiles: every outline whole then.
  std::map<QString, CurveCover> covers;
  if (!m_profilesFirst) {
    for (const auto& entry : profiles) {
      covers.try_emplace(entry.second);
    }
    for (const occ::handle<AIS_Shape>& object : m_sketchEntities) {
      const auto look = m_sketchEntityLooks.find(object.get());
      if (look == m_sketchEntityLooks.end() || look->second.point || look->second.construction ||
          look->second.centerline) {
        continue;
      }
      const auto info = m_pickInfo.find(object.get());
      if (info == m_pickInfo.end()) {
        continue;
      }
      const auto cover = covers.find(info->second.item.owner);
      if (cover != covers.end() && !object->Shape().IsNull()) {
        cover->second.add(object->Shape());
      }
    }
    for (auto& entry : covers) {
      entry.second.finish();
    }
  }
  // The regions' edges on them, on all cores, each edge a task of its own
  // (mitcad#5495: a region a task before, and the one round a dense
  // drawing's 202 holes has half of all the regions' edges, which one core
  // went through alone); the curves and the regions' copies are only read
  // there, and each task writes its own answer.
  const std::size_t count = profiles.size();
  std::vector<ProfileShape*> shapes(count, nullptr);
  struct OutlineEdge {
    std::size_t region = 0;
    const CurveCover* curves = nullptr;
    TopoDS_Edge edge;
    bool covered = false;
  };
  std::vector<OutlineEdge> edges;
  for (std::size_t at = 0; at < count; ++at) {
    shapes[at] = dynamic_cast<ProfileShape*>(profiles[at].first.get());
    const auto cover = covers.find(profiles[at].second);
    if (shapes[at] == nullptr || cover == covers.end() || cover->second.empty()) {
      continue;
    }
    for (TopoDS_Edge& edge : shapes[at]->outline()) {
      OutlineEdge asked;
      asked.region = at;
      asked.curves = &cover->second;
      asked.edge = std::move(edge);
      edges.push_back(std::move(asked));
    }
  }
  OSD_Parallel::For(
      0, static_cast<int>(edges.size()),
      [&edges](int i) {
        OutlineEdge& asked = edges[static_cast<std::size_t>(i)];
        asked.covered = asked.curves->coversEdge(asked.edge);
      },
      edges.size() < 16);
  std::vector<std::unordered_set<const TopoDS_TShape*>> covered(count);
  for (const OutlineEdge& asked : edges) {
    if (asked.covered) {
      covered[asked.region].insert(asked.edge.TShape().get());
    }
  }
  int changed = 0;
  for (std::size_t at = 0; at < count; ++at) {
    if (shapes[at] != nullptr && shapes[at]->setCovered(std::move(covered[at]))) {
      ++changed;
      if (redisplay) {
        // Its drawing only: its picks are the whole face's, whichever of
        // its edges the curves draw (mitcad#5495: made again too before,
        // for a dense drawing's 203 regions and their 42 771 edges).
        m_context->RecomputePrsOnly(profiles[at].first, false);
      }
    }
  }
  timing.setDetail(QStringLiteral("%1 regions, %2 changed").arg(count).arg(changed));
}

void OcctViewer::coverProfileOutlinesOf(const std::set<QString>* sketches) {
  std::vector<std::pair<occ::handle<AIS_Shape>, QString>> profiles;
  for (const auto& [key, profile] : m_profiles) {
    const QString sketch = QString::fromStdString(key.first);
    if (sketches == nullptr || sketches->count(sketch) != 0) {
      profiles.emplace_back(profile, sketch);
    }
  }
  coverProfileOutlines(profiles, true);
  logProfileOutlines();
}

void OcctViewer::logProfileOutlines() {
  int regions = 0;
  std::size_t edges = 0;
  std::size_t byCurves = 0;
  for (const auto& [key, profile] : m_profiles) {
    const auto* shape = dynamic_cast<const ProfileShape*>(profile.get());
    if (shape == nullptr) {
      continue;
    }
    ++regions;
    edges += shape->outlineEdges();
    byCurves += shape->coveredEdges();
  }
  const QString line = QStringLiteral("%1 regions, %2 of %3 edges drawn by their curves%4")
                           .arg(regions)
                           .arg(static_cast<qulonglong>(byCurves))
                           .arg(static_cast<qulonglong>(edges))
                           .arg(m_profilesFirst ? QStringLiteral(", whole while regions are on offer") : QString());
  if (line != m_loggedProfileOutlines) {
    m_loggedProfileOutlines = line;
    qDebug().noquote() << QStringLiteral("View profile outlines: %1").arg(line);
  }
}

void OcctViewer::setProfilesOfFirst(const QString& sketch) {
  if (sketch == m_profilesOfFirst) {
    return;
  }
  m_profilesOfFirst = sketch;
  // The hover found before was ordered the old way.
  m_context->ClearDetected(false);
  qDebug().noquote() << QStringLiteral("View profiles of %1 first")
                            .arg(sketch.isEmpty() ? QStringLiteral("no sketch") : sketch);
}

bool OcctViewer::profileOfFirstSketch(const occ::handle<SelectMgr_EntityOwner>& owner, bool first) const {
  if (m_profilesOfFirst.isEmpty() || !m_profilesFirst || owner.IsNull()) {
    return false;
  }
  const auto info = m_pickInfo.find(dynamic_cast<const AIS_InteractiveObject*>(owner->Selectable().get()));
  if (info == m_pickInfo.end() || info->second.item.kind != SelectKind::Profile) {
    return false;
  }
  return (info->second.item.owner == m_profilesOfFirst) == first;
}

namespace {

// The presentation an object shows now (its display mode's): one not
// computed yet, or to be computed again, is none; a shadow of it would
// draw what it was.
occ::handle<Graphic3d_Structure> shownPresentation(AIS_InteractiveObject* object) {
  if (object == nullptr) {
    return occ::handle<Graphic3d_Structure>();
  }
  for (NCollection_Sequence<occ::handle<PrsMgr_Presentation>>::Iterator it(object->Presentations()); it.More();
       it.Next()) {
    const occ::handle<PrsMgr_Presentation>& presentation = it.Value();
    if (!presentation.IsNull() && presentation->IsDisplayed() && !presentation->MustBeUpdated()) {
      return occ::handle<Graphic3d_Structure>(presentation);
    }
  }
  return occ::handle<Graphic3d_Structure>();
}

// The highlights as setHighlights draws them (mitcad#1631): the faces or
// the edges of one body picked through it (named by its shape, as
// boundaryPicks below) in one object, not one object each. A window over a
// large design picks thousands of edges; each its own object, with its own
// presentation and pick structures, took seconds to draw and as long to
// take away. A pick on the merged object still names the face or edge hit
// (itemFor names it through the body).
std::vector<HighlightDisplay> mergedHighlights(const std::vector<HighlightDisplay>& highlights) {
  std::vector<HighlightDisplay> units;
  units.reserve(highlights.size());
  struct Group {
    std::size_t unit = 0;
    TopoDS_Compound compound;
    int members = 1;
  };
  std::vector<Group> groups;
  QHash<QString, std::size_t> byKey;
  BRep_Builder builder;
  for (const HighlightDisplay& highlight : highlights) {
    if (highlight.shape.IsNull()) {
      continue;
    }
    const SelectKind kind = highlight.item.kind;
    if (!highlight.body || (kind != SelectKind::Face && kind != SelectKind::Edge)) {
      units.push_back(highlight);
      continue;
    }
    const unsigned flags = (highlight.pickable ? 1u : 0u) | (highlight.light ? 2u : 0u) |
                           (highlight.throughSolid ? 4u : 0u) | (highlight.hoverLook ? 8u : 0u) |
                           (highlight.inputLines ? 16u : 0u);
    const QString key = QStringLiteral("%1|%2|%3|%4|%5|%6")
                            .arg(static_cast<unsigned>(kind))
                            .arg(highlight.item.owner, highlight.item.occurrence)
                            .arg(reinterpret_cast<quintptr>(highlight.body.get()))
                            .arg(highlight.color.rgba())
                            .arg(flags);
    const auto found = byKey.constFind(key);
    // Placed alike by value: OCCT's IsEqual compares the locations' own
    // objects, and an occurrence's edges are each placed by one of its own
    // (MainWindow::placementOf). Every edge of a component's body was then an
    // object by itself, thousands of them over a large assembly (mitcad#6488).
    if (found == byKey.cend() ||
        !sameTransformation(units[groups[*found].unit].shape.Location().Transformation(),
                            highlight.shape.Location().Transformation())) {
      if (found == byKey.cend()) {
        byKey.insert(key, groups.size());
        groups.push_back(Group{units.size(), TopoDS_Compound(), 1});
      }
      units.push_back(highlight);
      continue;
    }
    Group& group = groups[*found];
    if (group.members == 1) {
      builder.MakeCompound(group.compound);
      builder.Add(group.compound, units[group.unit].shape.Located(TopLoc_Location()));
    }
    builder.Add(group.compound, highlight.shape.Located(TopLoc_Location()));
    ++group.members;
  }
  for (const Group& group : groups) {
    if (group.members > 1) {
      HighlightDisplay& unit = units[group.unit];
      unit.shape = TopoDS_Shape(group.compound).Located(unit.shape.Location());
    }
  }
  return units;
}

// A selected item as the log of the selection through the bodies names it
// (mitcad#1956, for UI tests): "face F2.b0/F2:side(c1)", "body F2.b0".
QString selectionThroughName(const SelectionItem& item) {
  return QStringLiteral("%1 %2%3")
      .arg(SelectionItem::kindName(item.kind), item.owner,
           item.name.isEmpty() ? QString() : QStringLiteral("/") + item.name);
}

} // namespace

void OcctViewer::setHighlights(const std::vector<HighlightDisplay>& highlights) {
  // What an earlier call left to draw is dropped (mitcad#1631): Esc, a
  // click on empty space or another selection while a large selection's
  // highlights are drawn.
  if (m_highlightTimer != nullptr) {
    m_highlightTimer->stop();
  }
  if (m_highlightBuild) {
    qDebug().noquote() << QStringLiteral("View highlights dropped: %1 of %2 left undrawn")
                              .arg(m_highlightBuild->units.size() - m_highlightBuild->next)
                              .arg(m_highlightBuild->units.size());
    m_highlightBuild.reset();
  }
  for (const occ::handle<AIS_Shape>& highlight : m_highlights) {
    remove(highlight);
  }
  m_highlights.clear();
  if (!m_stencilHighlights.empty()) {
    m_stencilHighlights.clear(); // mitcad#5399
    m_bodyStencilDirty = true;
  }
  m_outlinePickLines.clear();
  m_profileHighlights.clear();
  m_drawnHighlightLine.clear();
  m_drawnHighlightFill.clear();
  eraseSelectionShadows();
  m_selectionThroughItems.clear(); // the copies went with the highlights (mitcad#1956)
  m_selectionThroughCopies = 0;
  m_selectionFills = 0; // mitcad#5809
  m_selectionFillShadows = 0;
  if (&highlights != &m_shownHighlights) {
    m_shownHighlights = highlights;
  }
  HighlightBuild build;
  build.clock.start();
  QStringList bodies; // highlighted whole, for the log
  QStringList profiles; // "F1/r{...} 2 faces", for the log
  // Where faces, edges, vertices, datums and profiles are highlighted, for
  // UI tests ("face F2.b0/F2:side(c1) in O1 at 60.0,0.0,10.0": the middle
  // of its bounding box in the design, mitcad#432; a profile of a sketch on
  // a curved face on that face, mitcad#1908).
  build.logPlaces = qEnvironmentVariableIsSet("MITCAD_LOG_PICKS");
  QStringList places;
  // The sketch curves and points highlighted, for the log (mitcad#897).
  int sketchCurveHighlights = 0;
  int sketchPointHighlights = 0;
  for (const HighlightDisplay& highlight : m_shownHighlights) {
    if (highlight.shape.IsNull()) {
      continue;
    }
    ++build.asked;
    const SelectKind kind = highlight.item.kind;
    // A curve feature's curve too, where it is drawn (mitcad#3074).
    if (build.logPlaces && (kind == SelectKind::Face || kind == SelectKind::Edge || kind == SelectKind::Vertex ||
                            kind == SelectKind::Plane || kind == SelectKind::Axis || kind == SelectKind::Point ||
                            kind == SelectKind::Profile || isFeatureCurve(highlight.item))) {
      Bnd_Box box;
      BRepBndLib::Add(highlight.shape, box);
      if (!box.IsVoid()) {
        gp_Pnt middle((box.CornerMin().XYZ() + box.CornerMax().XYZ()) / 2.0);
        if (m_originOnScreen && isOriginItem(highlight.item)) {
          // The origin's shape is in device pixels (setOriginLook): where
          // it is in the model now.
          middle = gp_Pnt(middle.XYZ() * (modelPerPixel(gp::Origin()) / devicePixelRatioF()));
        } else if (const std::optional<gp_Pnt> anchor = screenDatumAnchor(highlight.item)) {
          // A construction plane or axis kept at a size on the screen
          // (mitcad#4634): its pixels about where it is drawn.
          middle = anchor->Translated(gp_Vec(middle.XYZ()) * (modelPerPixel(*anchor) / devicePixelRatioF()));
        }
        const SelectionItem& item = highlight.item;
        places << QStringLiteral("%1 %2%3%4 at %5,%6,%7")
                      .arg(SelectionItem::kindName(kind), item.owner,
                           item.name.isEmpty() ? QString() : QStringLiteral("/") + item.name,
                           item.occurrence.isEmpty() ? QString() : QStringLiteral(" in ") + item.occurrence)
                      .arg(middle.X(), 0, 'f', 1)
                      .arg(middle.Y(), 0, 'f', 1)
                      .arg(middle.Z(), 0, 'f', 1);
      }
    }
    if (kind == SelectKind::Body) {
      bodies << (highlight.item.occurrence.isEmpty()
                     ? highlight.item.owner
                     : QStringLiteral("%1 in %2").arg(highlight.item.owner, highlight.item.occurrence));
    } else if (kind == SelectKind::Profile) {
      int faces = 0;
      for (TopExp_Explorer face(highlight.shape, TopAbs_FACE); face.More(); face.Next()) {
        ++faces;
      }
      profiles << QStringLiteral("%1/%2 %3 face%4")
                      .arg(highlight.item.owner, highlight.item.name)
                      .arg(faces)
                      .arg(faces == 1 ? QString() : QStringLiteral("s"));
    }
    if (kind == SelectKind::SketchPoint) {
      ++sketchPointHighlights;
    } else if (kind == SelectKind::SketchCurve) {
      ++sketchCurveHighlights;
    }
  }
  build.sketch = QStringLiteral("%1 curve%2, %3 point%4")
                     .arg(sketchCurveHighlights)
                     .arg(sketchCurveHighlights == 1 ? QString() : QStringLiteral("s"))
                     .arg(sketchPointHighlights)
                     .arg(sketchPointHighlights == 1 ? QString() : QStringLiteral("s"));
  // The sketch curves' highlights' line types, in order (mitcad#1619).
  m_sketchHighlightLines = sketchHighlightLines(m_shownHighlights);
  build.bodies = bodies.isEmpty() ? QStringLiteral("none") : bodies.join(QStringLiteral(", "));
  build.profiles = profiles.isEmpty() ? QStringLiteral("none") : profiles.join(QStringLiteral("; "));
  build.places = places.isEmpty() ? QStringLiteral("none") : places.join(QStringLiteral("; "));
  build.units = mergedHighlights(m_shownHighlights);
  // A body's faces or edges in one object: how many are drawn for how many
  // asked (mitcad#6488).
  if (timingLogged() && build.units.size() != build.asked) {
    qDebug().noquote() << QStringLiteral("View highlights merged: %1 asked, %2 drawn")
                              .arg(build.asked)
                              .arg(build.units.size());
  }
  m_highlightBuild = std::move(build);
  drawHighlightSlice();
}

bool OcctViewer::highlightsPending() const { return m_highlightBuild.has_value(); }

namespace {

// The picks' search trees ahead of the picks (mitcad#5877), in ms: how long
// after the frame that shows a change they are begun, how long a slice of
// them holds up the window, and when it is tried again while the view is
// turned, a button is held or the model computes.
constexpr int kPickTreesAfterMs = 50;
constexpr int kPickTreesSliceMs = 5;
constexpr int kPickTreesRetryMs = 100;

} // namespace

void OcctViewer::startPickTrees() {
  if ((m_pickTreesWanted || m_pickTreesQueued) && !m_pickTreesTimer->isActive()) {
    m_pickTreesTimer->start(kPickTreesAfterMs);
  }
}

void OcctViewer::buildPickTreesSlice() {
  if (!m_documentVisible) {
    return; // goes on from the first frame of the design's tab shown again
  }
  if (m_pickingSuspended || isNavigating() || PressedMouseButtons() != Aspect_VKeyMouse_NONE || BusyTurns::active()) {
    m_pickTreesTimer->start(kPickTreesRetryMs);
    return;
  }
  QElapsedTimer clock;
  clock.start();
  if (!m_pickTreesQueued) {
    if (!m_pickTreesWanted) {
      return;
    }
    m_pickTreesWanted = false;
    m_pickTreesQueued = true;
    m_pickTreesNs = 0;
    queuePickTrees(m_context);
  }
  const bool more = buildPickTrees(m_context, kPickTreesSliceMs);
  const qint64 took = clock.nsecsElapsed();
  m_pickTreesNs += took;
  StepTimings::add(QStringLiteral("pick trees"), took / 1000000);
  if (more) {
    m_pickTreesTimer->start(0); // the events that came meanwhile first
    return;
  }
  m_pickTreesQueued = false;
  if (timingLogged()) {
    qDebug().noquote() << QStringLiteral("Timing pick trees: %1 ms")
                              .arg(static_cast<double>(m_pickTreesNs) / 1.0e6, 0, 'f', 2);
  }
  startPickTrees(); // what changed meanwhile
}

void OcctViewer::drawHighlightSlice() {
  if (!m_highlightBuild) {
    return;
  }
  HighlightBuild& build = *m_highlightBuild;
  QElapsedTimer slice;
  slice.start();
  // How long this slice draws before the event loop runs again
  // (mitcad#1631): the rest is drawn in later turns, so that Esc, a click or
  // another selection is handled meanwhile and drops what is left.
  const qint64 sliceMs = highlightSliceMs(m_sceneFrameMs);
  // No shadow is checked against its body while they are drawn
  // (refreshSelectionShadows, from sceneChanged).
  m_drawingHighlights = true;
  while (build.next < build.units.size()) {
    drawHighlight(build.units[build.next]);
    ++build.next;
    // One a slice for UI tests (MITCAD_TEST_HIGHLIGHT_STEP_MS), so that
    // Esc surely comes while they are drawn.
    if (m_highlightStepMs >= 0 || slice.elapsed() >= sliceMs) {
      break;
    }
  }
  ++build.slices;
  if (build.next < build.units.size()) {
    // What is drawn so far shows; the rest after the input waiting.
    sceneChanged();
    m_drawingHighlights = false;
    m_highlightTimer->start(m_highlightStepMs >= 0 ? m_highlightStepMs : 0);
    return;
  }
  const HighlightBuild done = std::move(build);
  m_highlightBuild.reset();
  if (done.sketch != m_loggedSketchHighlights) {
    m_loggedSketchHighlights = done.sketch;
    qDebug().noquote() << QStringLiteral("Sketch highlights: %1").arg(done.sketch);
  }
  // "Sketch highlight lines: 1 dashed" (mitcad#1619): how many of the
  // sketch curves' highlights are drawn in each line type.
  QStringList lineCounts;
  for (const Aspect_TypeOfLine type : {Aspect_TOL_SOLID, Aspect_TOL_DASH, Aspect_TOL_DOTDASH}) {
    const int count =
        static_cast<int>(std::count(m_sketchHighlightLines.cbegin(), m_sketchHighlightLines.cend(), type));
    if (count > 0) {
      lineCounts << QStringLiteral("%1 %2").arg(count).arg(lineTypeName(type));
    }
  }
  const QString loggedLines = lineCounts.isEmpty() ? QStringLiteral("none") : lineCounts.join(QStringLiteral(", "));
  if (loggedLines != m_loggedSketchHighlightLines) {
    m_loggedSketchHighlightLines = loggedLines;
    qDebug().noquote() << QStringLiteral("Sketch highlight lines: %1").arg(loggedLines);
  }
  // "View highlight line: edge 8 px (4 x ratio 2), color #1f7aff; plain
  // edges 1 px" (mitcad#1803): how wide and in what colour an edge's or a
  // curve's highlight is drawn, again after highlights without one.
  if (m_drawnHighlightLine.isEmpty()) {
    m_loggedHighlightLine.clear();
  } else if (m_drawnHighlightLine != m_loggedHighlightLine) {
    m_loggedHighlightLine = m_drawnHighlightLine;
    qDebug().noquote() << QStringLiteral("View highlight line: %1").arg(m_drawnHighlightLine);
  }
  // "View highlight fill: face #806000, boundaries #ffff00" (mitcad#4295):
  // the fill and the boundary lines of the last face, feature, profile,
  // plane, body or component highlight drawn in the selection's look, again
  // after highlights without one.
  if (m_drawnHighlightFill.isEmpty()) {
    m_loggedHighlightFill.clear();
  } else if (m_drawnHighlightFill != m_loggedHighlightFill) {
    m_loggedHighlightFill = m_drawnHighlightFill;
    qDebug().noquote() << QStringLiteral("View highlight fill: %1").arg(m_drawnHighlightFill);
  }
  if (done.bodies != m_loggedBodyHighlights) {
    m_loggedBodyHighlights = done.bodies;
    qDebug().noquote() << QStringLiteral("View body highlights: %1").arg(done.bodies);
  }
  if (done.profiles != m_loggedProfileHighlights) {
    m_loggedProfileHighlights = done.profiles;
    qDebug().noquote() << QStringLiteral("View profile highlights: %1").arg(done.profiles);
  }
  if (done.logPlaces && done.places != m_loggedHighlightPlaces) {
    m_loggedHighlightPlaces = done.places;
    qDebug().noquote() << QStringLiteral("View highlight places: %1").arg(done.places);
  }
  logSelectionThrough(); // mitcad#1956
  // For the UI tests (mitcad#5809): how many of the selection's face fills
  // and a selected body's face shadows are blended with the bodies' frame
  // (m_selectionFillLayer), again when that changed.
  const QString fills = QStringLiteral("%1 face fills, %2 body face shadows")
                            .arg(m_selectionFills)
                            .arg(m_selectionFillShadows);
  if (fills != m_loggedSelectionFills) {
    m_loggedSelectionFills = fills;
    qDebug().noquote() << QStringLiteral("View selection fills with the bodies: %1").arg(fills);
  }
  if (done.slices > 1) {
    // A large selection's highlights, drawn while the input was handled
    // (mitcad#1631): how many, as how many objects and shadows, how long.
    qDebug().noquote() << QStringLiteral("View highlights drawn: %1 in %2 object(s) and %3 shadow(s), "
                                         "%4 slices, %5 ms")
                              .arg(done.asked)
                              .arg(m_highlights.size())
                              .arg(m_selectionShadows.size())
                              .arg(done.slices)
                              .arg(done.clock.elapsed());
  }
  sceneChanged();
  m_drawingHighlights = false;
}

void OcctViewer::markBodyStencil() {
  if (!m_bodyStencilDirty || m_context.IsNull()) {
    return;
  }
  m_bodyStencilDirty = false;
  if (!m_bodyStencil) {
    m_bodyStencil = std::make_shared<BodyStencilFrame>();
  }
  // The frame's second pass, last in the visible edges' layer: after every
  // body's edges and the selection's shadows of them.
  if (m_bodyStencilFinisher.IsNull()) {
    m_bodyStencilFinisher = new BodyStencilFinisher(m_bodyStencil);
    m_bodyStencilFinisher->SetZLayer(m_edgeLayer);
    m_context->Display(m_bodyStencilFinisher, 0, -1, false);
    m_context->SetDisplayPriority(m_bodyStencilFinisher, Graphic3d_DisplayPriority_Topmost);
  }
  const auto structureOf = [](const occ::handle<AIS_Shape>& object) {
    const occ::handle<Graphic3d_Structure> shown = shownPresentation(object.get());
    return shown.IsNull() ? occ::handle<BodyStencilStructure>()
                          : occ::handle<BodyStencilStructure>::DownCast(shown->CStructure());
  };
  // Each body drawn with its edges in sight apart (drawsEdgeLayers) by its
  // number, 1 to 255 in turn; a copy of an instanced set by its own
  // structures (each connected to the set's shared presentation).
  int next = 0;
  // Each numbered body's number and fill offset, for its highlights.
  std::map<std::string, std::pair<std::uint8_t, Graphic3d_PolygonOffset>> numbered;
  for (auto& [key, entry] : m_bodies) {
    if (entry.object.IsNull() || entry.visibleEdges.IsNull()) {
      continue;
    }
    const occ::handle<BodyStencilStructure> faces = structureOf(entry.object);
    const occ::handle<BodyStencilStructure> edges = structureOf(entry.visibleEdges);
    if (faces.IsNull() || edges.IsNull()) {
      // Shown but not computed yet: named at a later frame.
      if (m_context->IsDisplayed(entry.object)) {
        m_bodyStencilDirty = true;
      }
      continue;
    }
    const auto id = static_cast<std::uint8_t>(1 + next % 255);
    ++next;
    const Graphic3d_PolygonOffset offset = entry.object->Attributes()->ShadingAspect()->Aspect()->PolygonOffset();
    faces->setRole(BodyStencilStructure::Role::Faces, id, offset, m_bodyStencil);
    edges->setRole(BodyStencilStructure::Role::Edges, id, offset, m_bodyStencil);
    numbered.emplace(key, std::make_pair(id, offset));
  }
  // The highlights drawn as objects of their own on a numbered body
  // (mitcad#5399): their lines by its number in the immediate layers, the
  // widest of them for the depth they meet the other bodies' faces at.
  QStringList onBodies;
  double widest = 1.0;
  for (const StencilHighlight& highlight : m_stencilHighlights) {
    const occ::handle<BodyStencilStructure> structure = structureOf(highlight.object);
    if (structure.IsNull()) {
      if (m_context->IsDisplayed(highlight.object)) {
        m_bodyStencilDirty = true;
      }
      continue;
    }
    const auto body = numbered.find(highlight.body);
    if (body == numbered.end()) {
      // Its body takes no part (a style without the frame, not drawn):
      // drawn as before.
      structure->setRole(BodyStencilStructure::Role::None, 0, Graphic3d_PolygonOffset(), nullptr);
      continue;
    }
    structure->setRole(BodyStencilStructure::Role::Highlight, body->second.first, body->second.second, m_bodyStencil);
    onBodies << QString::fromStdString(highlight.body);
    widest = std::max(widest, highlight.lineWidth);
  }
  onBodies.removeDuplicates();
  onBodies.sort();
  // While any takes part, the frame keeps a depth for them, from the next
  // full redraw (also when their widest line changes): one asked now, as a
  // highlight added alone redraws only the immediate layers; and the
  // highlights' finisher is drawn last in the top layer (shown only then:
  // an object there makes OCCT draw the immediate layers in each frame).
  const bool keep = !onBodies.isEmpty();
  if (!keep) {
    widest = 1.0;
  }
  if (keep != m_highlightStencilKept || widest != m_highlightStencilWidth) {
    m_highlightStencilKept = keep;
    m_highlightStencilWidth = widest;
    m_bodyStencil->keepForHighlights(keep, static_cast<float>(widest));
    // For the UI tests: how much nearer the faces their lines meet are.
    if (keep) {
      qDebug().noquote() << QStringLiteral("View highlight lines' depth: %1 px wide, the faces %2 of a pixel's slope "
                                           "nearer")
                                .arg(widest)
                                .arg(0.0 - BodyStencilFrame::highlightFactor(static_cast<float>(widest)), 0, 'f', 2);
    }
    if (keep && !m_view.IsNull()) {
      m_view->Invalidate();
    }
  }
  if (keep && m_highlightStencilFinisher.IsNull()) {
    m_highlightStencilFinisher = new BodyStencilFinisher(m_bodyStencil, true);
    m_highlightStencilFinisher->SetZLayer(Graphic3d_ZLayerId_Top);
  }
  if (!m_highlightStencilFinisher.IsNull()) {
    const bool shown = m_context->IsDisplayed(m_highlightStencilFinisher);
    if (keep && !shown) {
      m_context->Display(m_highlightStencilFinisher, 0, -1, false);
      m_context->SetDisplayPriority(m_highlightStencilFinisher, Graphic3d_DisplayPriority_Topmost);
    } else if (!keep && shown) {
      m_context->Erase(m_highlightStencilFinisher, false);
    }
  }
  // For the UI tests: the bodies whose highlights take part.
  const QString logged = keep ? onBodies.join(QStringLiteral(", ")) : QStringLiteral("none");
  if (logged != m_loggedStencilHighlights) {
    m_loggedStencilHighlights = logged;
    qDebug().noquote() << QStringLiteral("View highlights on bodies: %1").arg(logged);
  }
}

std::string OcctViewer::highlightBody(const HighlightDisplay& highlight) const {
  const SelectionItem& item = highlight.item;
  const std::string occurrence = item.occurrence.toStdString();
  switch (item.kind) {
  case SelectKind::Face:
  case SelectKind::Edge:
  case SelectKind::Vertex:
  case SelectKind::Body: {
    // Named by its body (as shadowSources finds a whole body's).
    const std::string uid = item.owner.toStdString();
    const std::string key = occurrence.empty() ? uid : uid + "@" + occurrence;
    const auto entry = m_bodies.find(key);
    if (entry == m_bodies.end() || entry->second.uid != uid || entry->second.occurrence != occurrence ||
        entry->second.object.IsNull()) {
      return std::string();
    }
    return key;
  }
  case SelectKind::Feature: {
    // The faces it made, taken from the bodies' shapes
    // (MainWindow::itemShape): the one body of its occurrence that holds
    // them all, none when they are on several.
    std::unordered_set<const TopoDS_TShape*> faces;
    for (TopExp_Explorer it(highlight.shape, TopAbs_FACE); it.More(); it.Next()) {
      faces.insert(it.Current().TShape().get());
    }
    if (faces.empty()) {
      return std::string();
    }
    for (const auto& [key, entry] : m_bodies) {
      if (entry.occurrence != occurrence || !entry.shape || entry.object.IsNull()) {
        continue;
      }
      std::unordered_set<const TopoDS_TShape*> left = faces;
      for (TopExp_Explorer it(entry.shape->occt(), TopAbs_FACE); it.More() && !left.empty(); it.Next()) {
        left.erase(it.Current().TShape().get());
      }
      if (left.size() == faces.size()) {
        continue; // none of them
      }
      return left.empty() ? key : std::string();
    }
    return std::string();
  }
  default:
    return std::string();
  }
}

std::vector<OcctViewer::ShadowSource> OcctViewer::shadowSources(const HighlightDisplay& highlight) const {
  std::vector<ShadowSource> found;
  const SelectKind kind = highlight.item.kind;
  // Whole bodies in the plain selection look; a component's only where its
  // highlight takes no clicks (the idle selection, whose filter never takes
  // components): the shadows take none, the bodies under them do.
  const bool plain = !highlight.shape.IsNull() && !highlight.inputLines && !highlight.hoverLook &&
                     !highlight.light && !highlight.opaqueWholeBody && highlight.wholeBodyBoundaries;
  if (!plain || (kind != SelectKind::Body && (kind != SelectKind::Component || highlight.pickable))) {
    return found;
  }
  // A body's faces and its edges in sight (the hidden-edge styles' own
  // object); false when the body is not drawn now.
  const auto add = [&found](const BodyEntry& entry) {
    const occ::handle<Graphic3d_Structure> faces = shownPresentation(entry.object.get());
    if (faces.IsNull()) {
      return false;
    }
    found.push_back({faces, false});
    if (const occ::handle<Graphic3d_Structure> edges = shownPresentation(entry.visibleEdges.get()); !edges.IsNull()) {
      found.push_back({edges, true});
    }
    return true;
  };
  const std::string occurrence = highlight.item.occurrence.toStdString();
  if (kind == SelectKind::Body) {
    const std::string uid = highlight.item.owner.toStdString();
    const auto entry = m_bodies.find(occurrence.empty() ? uid : uid + "@" + occurrence);
    if (entry == m_bodies.end() || entry->second.uid != uid || entry->second.occurrence != occurrence ||
        !add(entry->second)) {
      found.clear();
    }
    return found;
  }
  // A component's: the bodies it places, its sub-occurrences' too (as
  // MainWindow::itemShape gathers them); all of them drawn, or none.
  const std::string inside = occurrence + "/";
  for (const auto& [key, entry] : m_bodies) {
    (void)key;
    if ((entry.occurrence == occurrence || entry.occurrence.rfind(inside, 0) == 0) && !add(entry)) {
      found.clear();
      return found;
    }
  }
  return found;
}

bool OcctViewer::drawHighlightShadows(const HighlightDisplay& highlight) {
  // A selected body drawn as one object (mitcad#1631): shadows of the
  // presentations the view shows of it, drawn in the selection's look, as
  // the Browser's hover draws a body (drawBrowserHover). Nothing is computed
  // for them: no presentation of their own and no pick structures, which
  // took seconds for every body of a large design and as long to take
  // away. They take no clicks; the bodies under them do, as before.
  const std::vector<ShadowSource> sources = shadowSources(highlight);
  if (sources.empty()) {
    return false;
  }
  occ::handle<Prs3d_Drawer> look = new Prs3d_Drawer();
  // The line aspects setHighlightStyle widens are its own (drawBrowserHover).
  look->SetLink(m_context->HighlightStyle(Prs3d_TypeOfHighlight_Dynamic));
  look->SetOwnLineAspects();
  // The faces in the highlight's fill (Selected face color, mitcad#4295),
  // the edges in sight in its colour; lit without shine (mitcad#5422).
  setHighlightStyle(look, occtColor(highlight.color), occtColor(highlight.fill()),
                    litFillMaterial(highlight.faintWhole ? kLightTransparency : kWholeTransparency,
                                    m_selectionFillReflectance),
                    highlightEdgeWidth(), highlightBoundaryWidth());
  if (!highlight.faintWhole) {
    noteHighlightFill(highlight.item.kind, look->BasicFillAreaAspect()->InteriorColor(), look->Color());
  }
  // As a highlight's faces. OCCT draws a shadow's triangles with their own
  // groups' polygon offset, not this one (the look gives them only its
  // colours and transparency): the faces' shadow lies at the body's faces'
  // depth, shown where they are the nearest and hidden where they are, also
  // behind a thin plate zoomed far out (mitcad#5393). The edges' shadow,
  // drawn in their layer, takes part in the view's body stencil as them
  // (view/BodyStencil.hpp, BodyStencilShadow).
  look->BasicFillAreaAspect()->SetPolygonOffsets(Aspect_POM_Fill, -1.0f, -4.0f);
  const occ::handle<Graphic3d_StructureManager> manager = m_viewer->StructureManager();
  for (const ShadowSource& source : sources) {
    occ::handle<Prs3d_PresentationShadow> shadow = new Prs3d_PresentationShadow(manager, source.presentation);
    // The faces over the body with the bodies' frame (mitcad#5809, see
    // m_selectionFillLayer; in the top layer before, blended again over the
    // frame's copy); the edges in sight with the body's own, drawn after
    // them in the selection's colour.
    const bool fillsWithBodies = !source.edges && m_selectionFillLayer != Graphic3d_ZLayerId_UNKNOWN;
    shadow->SetZLayer(source.edges      ? m_edgeLayer
                      : fillsWithBodies ? m_selectionFillLayer
                                        : Graphic3d_ZLayerId_Top);
    m_selectionFillShadows += fillsWithBodies ? 1 : 0;
    if (source.edges) {
      shadow->SetDisplayPriority(Graphic3d_DisplayPriority_Above);
    }
    shadow->SetClipPlanes(source.presentation->ClipPlanes());
    shadow->CStructure()->ViewAffinity = source.presentation->CStructure()->ViewAffinity;
    shadow->CStructure()->IsForHighlight = 1;
    shadow->Highlight(look, false); // shown with its Display below
    shadow->Display();
    m_selectionShadows.push_back(shadow);
    m_selectionShadowSources.emplace_back(source.presentation.get(), source.presentation->Transformation().get());
  }
  m_shadowedHighlights.push_back(highlight);
  if (wantsSelectionThrough(highlight)) { // its faces, faint (mitcad#1956)
    if (m_sectionClip.IsNull() && facesApart(sources)) {
      drawSelectionThroughShadows(highlight, sources);
    } else {
      drawSelectionThrough(highlight, nullptr);
    }
  }
  return true;
}

bool OcctViewer::facesApart(const std::vector<ShadowSource>& sources) {
  // Each body's faces followed by its edges in sight (shadowSources).
  for (std::size_t i = 0; i < sources.size(); ++i) {
    if (!sources[i].edges && (i + 1 == sources.size() || !sources[i + 1].edges)) {
      return false;
    }
  }
  return true;
}

void OcctViewer::drawSelectionThroughShadows(const HighlightDisplay& highlight,
                                             const std::vector<ShadowSource>& sources) {
  // The look of drawSelectionThrough's copy of a whole body, drawn from the
  // triangles the view has of it already (mitcad#6488): a copy of its own
  // computed and uploaded them again for each selected body, also where one
  // instanced set holds them for every occurrence. No copy where a face was
  // left without a mesh, as there.
  if (!BRepTools::Triangulation(highlight.shape, Precision::Infinite(), true)) {
    return;
  }
  occ::handle<Prs3d_Drawer> look = new Prs3d_Drawer();
  look->SetLink(m_context->HighlightStyle(Prs3d_TypeOfHighlight_Dynamic));
  look->SetOwnLineAspects();
  setHighlightStyle(look, occtColor(highlight.color), occtColor(highlight.fill()),
                    litFillMaterial(kSelectionThroughFillTransparency, m_selectionFillReflectance),
                    highlightEdgeWidth(), highlightBoundaryWidth());
  const occ::handle<Graphic3d_StructureManager> manager = m_viewer->StructureManager();
  for (const ShadowSource& source : sources) {
    if (source.edges) {
      continue;
    }
    occ::handle<Prs3d_PresentationShadow> shadow = new Prs3d_PresentationShadow(manager, source.presentation);
    shadow->SetZLayer(m_selectionThroughFillLayer);
    shadow->SetClipPlanes(source.presentation->ClipPlanes());
    shadow->CStructure()->ViewAffinity = source.presentation->CStructure()->ViewAffinity;
    shadow->CStructure()->IsForHighlight = 1;
    shadow->Highlight(look, false); // shown with its Display below
    shadow->Display();
    // Its body's fill shadow is watched already (m_selectionShadowSources).
    m_selectionShadows.push_back(shadow);
  }
  ++m_selectionThroughCopies;
  m_selectionThroughItems << selectionThroughName(highlight.item);
}

void OcctViewer::eraseSelectionShadows() {
  for (const occ::handle<Graphic3d_Structure>& shadow : m_selectionShadows) {
    shadow->Erase();
  }
  m_selectionShadows.clear();
  m_selectionShadowSources.clear();
  m_shadowedHighlights.clear();
}

void OcctViewer::refreshSelectionShadows() {
  if (m_drawingHighlights || m_shadowedHighlights.empty()) {
    return;
  }
  // A body under them drawn anew, moved or no longer drawn: the
  // highlights drawn again (a shadow of a presentation taken away would
  // still draw it).
  std::vector<std::pair<const void*, const void*>> sources;
  sources.reserve(m_selectionShadowSources.size());
  for (const HighlightDisplay& highlight : m_shadowedHighlights) {
    for (const ShadowSource& source : shadowSources(highlight)) {
      sources.emplace_back(source.presentation.get(), source.presentation->Transformation().get());
    }
  }
  if (sources != m_selectionShadowSources) {
    setHighlights(m_shownHighlights);
  }
}

namespace {

// Whether every edge of `shape` carries its own 3D polyline, as the view's
// own sketch shapes do (giveViewEdgePolygons, cut as every line of the view
// is): drawn as it is, it draws the lines a copy cut the same would draw.
bool edgesHavePolylines(const TopoDS_Shape& shape) {
  bool any = false;
  for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
    TopLoc_Location location;
    if (BRep_Tool::Polygon3D(TopoDS::Edge(it.Current()), location).IsNull()) {
      return false;
    }
    any = true;
  }
  return any;
}

} // namespace

void OcctViewer::drawHighlight(const HighlightDisplay& highlight) {
  const SelectKind kind = highlight.item.kind;
  // A milling outline pick's edge or curve (AF3b P4): bolder, see below.
  const bool outline = isOutlinePickLine(highlight);
  const Quantity_Color color = occtColor(outline ? outlinePickColor(highlight.color) : highlight.color);
  // Faces of a body a job meshed for display that it left without a
  // triangulation (mitcad#4562): neither the highlight nor its copies mesh
  // them here, on the UI thread; they are left unfilled, as the body
  // leaves them, their boundaries drawn from the fine lines. Found once,
  // when a copy of the shape is first made (a selected body's shadows
  // need none).
  std::optional<bool> mayMeshFound;
  const auto mayMesh = [this, &highlight, &mayMeshFound]() {
    if (!mayMeshFound) {
      const std::size_t unmeshable = unmeshableFaces(highlight.shape, highlight.body.get());
      mayMeshFound = unmeshable == 0;
      if (unmeshable > 0) {
        qDebug().noquote() << QStringLiteral("View highlight faces without a mesh left unfilled: %1")
                                  .arg(static_cast<qulonglong>(unmeshable));
      }
    }
    return *mayMeshFound;
  };
  // Through what hides it (feature inspection): see below. On the
  // polylines of `copies` (mitcad#1633).
  const auto drawHidden = [this, &highlight, color, &mayMesh](const ViewEdges* copies) {
    // Topmost disables depth testing. A subdued dashed boundary locates
    // enclosed and rear faces; the normal shaded overlay is left intact.
    // A feature's input lines (mitcad#957) instead go to a layer of their
    // own after the top one, in the selection colour: the line in sight,
    // drawn after it, covers its copy, so only the hidden parts show
    // dashed, over the model's own edges.
    occ::handle<AIS_Shape> hidden = fineShape(highlight.shape, copies);
    drawWithoutMeshing(hidden, mayMesh());
    if (highlight.inputLines) {
      setEdgeStyle(hidden, color, kInputLineHiddenWidth * lineRatio(), Aspect_TOL_DASH);
    } else {
      setEdgeStyle(hidden, occtColor(highlight.color.darker(135)), 1.5, Aspect_TOL_DASH);
    }
    // Boundaries only: no lines across the faces (OCCT's wireframe draws
    // one U and one V iso line on each face by default, grey, which was
    // drawn over the input lines in the same screen column).
    const occ::handle<Prs3d_Drawer>& hiddenDrawer = hidden->Attributes();
    hiddenDrawer->SetUIsoAspect(new Prs3d_IsoAspect(occtColor(highlight.color), Aspect_TOL_DASH, 1.0, 0));
    hiddenDrawer->SetVIsoAspect(new Prs3d_IsoAspect(occtColor(highlight.color), Aspect_TOL_DASH, 1.0, 0));
    PickInfo hiddenInfo;
    hiddenInfo.item = highlight.item;
    hiddenInfo.highlight = true;
    display(hidden, AIS_WireFrame, std::move(hiddenInfo), false);
    m_context->SetZLayer(hidden, highlight.inputLines ? m_inputLineLayer : Graphic3d_ZLayerId_Topmost);
    m_highlights.push_back(hidden);
  };
  if (drawHighlightShadows(highlight)) {
    // A feature's body inspected through what hides it: its dashed copy
    // beside the shadows (ui-timeline-inspection: an enclosed body).
    if (highlight.throughSolid) {
      drawHidden(nullptr);
    }
    return;
  }
  // Named body sub-shapes are selected in local coordinates, as on the
  // body itself. The overlay's own faces, edges and vertices remain
  // available when its original body disappears behind a preview.
  const bool boundaryPicks = highlight.body &&
      (kind == SelectKind::Face || kind == SelectKind::Edge);
  // Its lines from the copies its body is drawn with where it has the
  // edges, so that the highlight lies on the line it highlights; a
  // sketch's curve's from a copy cut as the curve is (mitcad#1633). A
  // body's faces or edges merged into one highlight (mergedHighlights) are
  // all on the body's copies.
  const ViewEdges* ownBody = bodyEdges(highlight.body.get());
  // A dashed or dash-dot sketch curve's highlight with the curve's pieces
  // (mitcad#3076): its dashes lie on the curve's, whatever the camera does.
  const Aspect_TypeOfLine sketchLine = kind == SelectKind::SketchCurve && !highlight.inputLines
                                           ? sketchCurveLineType(highlight.item)
                                           : Aspect_TOL_SOLID;
  // A whole sketch's highlight from the shown sketch's own shapes
  // (MainWindow::itemShape), drawn as they are where each edge has its
  // polyline (mitcad#5257): no copy of each of a dense drawing's 22 571
  // edges, cut again as it was cut, at each click on its row.
  occ::handle<AIS_Shape> object =
      sketchLine != Aspect_TOL_SOLID ? occ::handle<AIS_Shape>(new SketchDashLines(highlight.shape))
      : kind == SelectKind::Sketch && !highlight.inputLines && edgesHavePolylines(highlight.shape)
          ? occ::handle<AIS_Shape>(new AIS_Shape(highlight.shape))
          : fineShape(boundaryPicks ? highlight.shape.Located(TopLoc_Location()) : highlight.shape, ownBody);
  if (boundaryPicks && !highlight.shape.Location().IsIdentity()) {
    object->SetLocalTransformation(highlight.shape.Location().Transformation());
  }
  // Its halo, see-through and hidden copies on the same polylines.
  const ViewEdges* lines = ownBody;
  if (const auto* fine = dynamic_cast<const FineLines<AIS_Shape>*>(object.get()); fine && fine->viewEdges()) {
    lines = fine->viewEdges().get();
  }
  // A body's faces and edges, a sketch's curves: drawn as they are, never
  // meshed here (drawWithoutMeshing, mitcad#1553), nor faces their body's
  // job could not mesh (mitcad#4562).
  drawWithoutMeshing(object, mayMesh());
  int mode = AIS_WireFrame;
  // A feature's inputs where they were (mitcad#957): lines, as the
  // selected edges are drawn. A construction curve's (an Intersection or
  // Helix Curve, mitcad#3075) as a selected edge is, not as faces.
  const SelectKind drawnAs =
      highlight.inputLines || isFeatureCurve(highlight.item) ? SelectKind::Edge : highlight.item.kind;
  // The body it lies on where it is drawn in the top layer (mitcad#5399):
  // its faces filled just in front of that body's faces, its lines by that
  // body's number (markBodyStencil, view/BodyStencil.hpp).
  const std::string onBody = highlight.light || highlight.inputLines ? std::string() : highlightBody(highlight);
  switch (drawnAs) {
  case SelectKind::Face:
  case SelectKind::Feature: // the faces it made (mitcad#28)
  case SelectKind::Profile:
  case SelectKind::Plane:
  case SelectKind::Body:
  case SelectKind::Component: {
    // Filled in the highlight's fill (Selected face color for the idle
    // selection, mitcad#4295), its boundaries in its colour below.
    object->SetColor(occtColor(highlight.fill()));
    // Lit without shine (litFillMaterial, mitcad#5422): a curved face keeps
    // its light and shadow under the fill, and no face washes out to white.
    // A hover look in a colour light does not change, as the hover's
    // (setHighlightStyle).
    object->SetMaterial(highlight.hoverLook ? flatMaterial(0.0f)
                                            : litFillMaterial(0.0f, m_selectionFillReflectance));
    const bool whole =
        highlight.item.kind == SelectKind::Body || highlight.item.kind == SelectKind::Component;
    object->SetTransparency(whole && highlight.opaqueWholeBody ? 0.0f
                            : highlight.hoverLook ? kHoverTransparency
                            : highlight.light || (whole && highlight.faintWhole) ? kLightTransparency
                            : whole         ? kWholeTransparency
                            : highlight.item.kind == SelectKind::Plane ? kPickedPlaneTransparency
                                                                       : kSelectedTransparency);
    // Drawn just in front of the face it covers. On a body drawn now, with
    // that body's own fill offset less a tenth of a pixel's slope
    // (mitcad#5399): a slope's pull toward the eye let a stiffener's face
    // behind a thin plate show through it zoomed far out, the plate being
    // pushed back by a slope; at its body's depth it is hidden where its
    // faces are. Elsewhere a slope in front, as before.
    Graphic3d_PolygonOffset fillOffset;
    fillOffset.Mode = Aspect_POM_Fill;
    fillOffset.Factor = -1.0f;
    fillOffset.Units = -4.0f;
    if (!onBody.empty()) {
      const BodyEntry& body = m_bodies.at(onBody);
      const Graphic3d_PolygonOffset own = body.object->Attributes()->ShadingAspect()->Aspect()->PolygonOffset();
      fillOffset.Factor = own.Factor - BodyStencilFrame::kHighlightLift;
      fillOffset.Units = own.Units - BodyStencilFrame::kHighlightUnits;
    }
    object->Attributes()->ShadingAspect()->Aspect()->SetPolygonOffsets(fillOffset.Mode, fillOffset.Factor,
                                                                       fillOffset.Units);
    if (highlight.hoverLook) {
      // For the UI tests (mitcad#5486): how a hover's faces in sight are
      // drawn (the timeline's hover of a plate in sight lost its tint after
      // a change of the visual style): the body they lie on, their fill
      // offset against that body's faces' (factor/units), their
      // see-through level and how many of them have a mesh to fill.
      int faces = 0;
      int meshed = 0;
      for (TopExp_Explorer face(highlight.shape, TopAbs_FACE); face.More(); face.Next()) {
        ++faces;
        TopLoc_Location location;
        if (!BRep_Tool::Triangulation(TopoDS::Face(face.Current()), location).IsNull()) {
          ++meshed;
        }
      }
      QString against = QStringLiteral("no body's");
      if (!onBody.empty()) {
        const Graphic3d_PolygonOffset own =
            m_bodies.at(onBody).object->Attributes()->ShadingAspect()->Aspect()->PolygonOffset();
        against = QStringLiteral("%1 (its faces %2/%3)")
                      .arg(QString::fromStdString(onBody))
                      .arg(own.Factor, 0, 'f', 2)
                      .arg(own.Units, 0, 'f', 2);
      }
      const QString line = QStringLiteral("View hover faces in sight: on %1, fill offset %2/%3, %4% see-through, "
                                          "%5 of %6 faces meshed")
                               .arg(against)
                               .arg(fillOffset.Factor, 0, 'f', 2)
                               .arg(fillOffset.Units, 0, 'f', 2)
                               .arg(qRound(kHoverTransparency * 100.0f))
                               .arg(meshed)
                               .arg(faces);
      if (line != m_loggedHoverFaces) {
        m_loggedHoverFaces = line;
        qDebug().noquote() << line;
      }
    }
    const occ::handle<Prs3d_Drawer>& drawer = object->Attributes();
    drawer->SetFaceBoundaryDraw(!highlight.light && (!whole || highlight.wholeBodyBoundaries));
    drawer->SetFaceBoundaryAspect(new Prs3d_LineAspect(color, Aspect_TOL_SOLID, highlightBoundaryWidth()));
    if (!highlight.light && !highlight.hoverLook && !highlight.faintWhole) {
      noteHighlightFill(highlight.item.kind, drawer->ShadingAspect()->Color(),
                        drawer->FaceBoundaryDraw() ? drawer->FaceBoundaryAspect()->Aspect()->Color()
                                                   : std::optional<Quantity_Color>());
    }
    // A selection's faces (a face, a feature's faces, a body's or a
    // component's) filled with the bodies' frame (mitcad#5809, see
    // m_selectionFillLayer): an object of their own, with the same fill,
    // material, see-through level and offset, no lines and no picks; this
    // object keeps its boundaries and its picks in the top layer, its faces
    // left unfilled there (OCCT draws no triangles of an empty interior).
    // A hover look (a timeline hover) and a light tint keep theirs: a hover
    // redraws only the immediate layers, and a tint is in the default
    // layer already.
    if (!highlight.light && !highlight.hoverLook && m_selectionFillLayer != Graphic3d_ZLayerId_UNKNOWN &&
        (highlight.item.kind == SelectKind::Face || highlight.item.kind == SelectKind::Feature || whole)) {
      occ::handle<AIS_Shape> fill = new AIS_Shape(object->Shape());
      if (object->HasTransformation()) {
        fill->SetLocalTransformation(object->LocalTransformation());
      }
      drawWithoutMeshing(fill, mayMesh());
      fill->SetColor(occtColor(highlight.fill()));
      fill->SetMaterial(litFillMaterial(0.0f, m_selectionFillReflectance));
      fill->SetTransparency(object->Transparency());
      fill->Attributes()->ShadingAspect()->Aspect()->SetPolygonOffsets(fillOffset.Mode, fillOffset.Factor,
                                                                     fillOffset.Units);
      fill->Attributes()->SetFaceBoundaryDraw(false);
      fill->SetZLayer(m_selectionFillLayer);
      m_context->Display(fill, AIS_Shaded, -1, false);
      m_highlights.push_back(fill);
      ++m_selectionFills;
      drawer->ShadingAspect()->Aspect()->SetInteriorStyle(Aspect_IS_EMPTY);
    }
    mode = AIS_Shaded;
    break;
  }
  case SelectKind::SketchPoint: {
    // A filled ball in the highlight's colour with a thin light outline,
    // apart from the plain marker and a curve's highlight (mitcad#946).
    const double ratio = devicePixelRatioF();
    setPointImage(object, sketchMarkerImage(sketch::pointBallKey(highlight.color, ratio),
                                            sketch::pointBallImage(highlight.color, ratio)));
    break;
  }
  case SelectKind::Vertex:
  case SelectKind::Point:
    setPointStyle(object, color, Aspect_TOM_BALL, 1.5);
    break;
  default:
    if (highlight.inputLines) {
      // Lighter on a dark background, where the plain selection blue
      // has little contrast (mitcad#957).
      setEdgeStyle(object, m_backgroundDark ? occtColor(kInputLineColorDark) : color, kInputLineWidth * lineRatio());
    } else {
      // Wider than a plain edge, by the Selected line width and the
      // device pixel ratio (mitcad#1803). A sketch curve's in its own line
      // type (mitcad#1619): a selected construction line stays dashed, a
      // centre line dash-dot, its pieces laid on the curve as the curve's
      // (mitcad#3076). Over a projected curve never narrower than the
      // curve (Projected line width, mitcad#4536).
      // A milling outline pick's (AF3b P4) kOutlinePickExtraWidth wider,
      // over a darker rim in the sketch halos' layer, just before the top
      // one and against the same depth.
      const double width =
          (kind == SelectKind::SketchCurve ? sketchCurveHighlightWidth(highlight.item) : highlightEdgeWidth()) +
          (outline ? kOutlinePickExtraWidth * lineRatio() : 0.0);
      setEdgeStyle(object, color, width);
      setSketchDash(object, sketchDashOf(sketchLine), width);
      noteHighlightLine(kind, object);
      if (outline) {
        const QColor rimColor = outlinePickColor(highlight.color).darker(200);
        const double rimWidth = width + 2.0 * kOutlinePickRim * lineRatio();
        occ::handle<AIS_Shape> rim = fineShape(highlight.shape, lines);
        drawWithoutMeshing(rim, mayMesh());
        setEdgeStyle(rim, occtColor(rimColor), rimWidth);
        PickInfo rimInfo;
        rimInfo.item = highlight.item;
        rimInfo.highlight = true;
        rim->SetLocalTransformation(object->LocalTransformation());
        display(rim, AIS_WireFrame, std::move(rimInfo), false);
        m_context->SetZLayer(rim, m_sketchHaloLayer);
        m_highlights.push_back(rim);
        liftOutlinePickLine(rim);
        m_drawnHighlightLine +=
            QStringLiteral("; outline pick, rim %1 px %2").arg(rimWidth).arg(rimColor.name());
      }
    }
    break;
  }
  if (highlight.inputLines && m_backgroundDark) {
    // The dark halo of a sketch's lines under the part in sight, against
    // the scene's depth: the lines stand apart from the background and
    // from the amber faces of their feature.
    occ::handle<AIS_Shape> halo = fineShape(highlight.shape, lines);
    drawWithoutMeshing(halo, mayMesh());
    setEdgeStyle(halo, kSketchHaloDark, kInputLineHaloWidth * lineRatio());
    PickInfo haloInfo;
    haloInfo.item = highlight.item;
    haloInfo.highlight = true;
    display(halo, AIS_WireFrame, std::move(haloInfo), false);
    m_context->SetZLayer(halo, m_sketchHaloLayer);
    m_highlights.push_back(halo);
  }
  if (highlight.hoverLook && mode == AIS_Shaded) {
    // Through what hides it, as the Browser's hover (drawBrowserHover):
    // the faces fainter in the layer without a depth test, their
    // boundaries opaque, so that a part hidden inside shows its outline.
    occ::handle<AIS_Shape> through = fineShape(highlight.shape, lines);
    drawWithoutMeshing(through, mayMesh());
    through->SetColor(color);
    through->SetMaterial(flatMaterial(0.0f));
    through->SetTransparency(kBrowserHoverThroughTransparency);
    const occ::handle<Prs3d_Drawer>& throughDrawer = through->Attributes();
    throughDrawer->SetFaceBoundaryDraw(true);
    throughDrawer->SetFaceBoundaryAspect(new Prs3d_LineAspect(color, Aspect_TOL_SOLID, highlightBoundaryWidth()));
    PickInfo throughInfo;
    throughInfo.item = highlight.item;
    throughInfo.highlight = true;
    display(through, AIS_Shaded, std::move(throughInfo), false);
    m_context->SetZLayer(through, m_browserHoverLayer);
    m_highlights.push_back(through);
  }
  if (highlight.throughSolid) {
    drawHidden(lines);
  }
  PickInfo info;
  info.item = highlight.item;
  info.highlight = true;
  info.body = boundaryPicks ? highlight.body : nullptr;
  // A whole sketch's highlight displayed with its picks, timed with
  // MITCAD_LOG_TIMING (mitcad#5833): a dense drawing's entities in one
  // object, made as its timeline row is clicked before sketch mode.
  std::optional<ScopedTiming> wholeSketch;
  if (kind == SelectKind::Sketch) {
    wholeSketch.emplace("highlight display");
    wholeSketch->setDetail(QStringLiteral("whole sketch %1, %2")
                               .arg(highlight.item.owner,
                                    highlight.pickable ? QStringLiteral("with its picks") : QStringLiteral("no picks")));
  }
  display(object, mode, std::move(info), highlight.pickable);
  wholeSketch.reset();
  if (outline) {
    liftOutlinePickLine(object); // over the faces it lies between (AF3b P4)
  }
  if (kind == SelectKind::SketchPoint) {
    // With the plain markers, after the curves' highlights, and drawn
    // after them in that layer, so that the ball covers its point's
    // marker (mitcad#897).
    m_context->SetZLayer(object, m_sketchPointLayer);
    m_context->SetDisplayPriority(object, kSketchPointHighlightPriority);
  } else {
    // A light tint stays with the bodies, under the highlights on top;
    // a feature's input line in sight over its dashed copy (mitcad#957).
    // A selected region with the regions, over them, where they are
    // drawn through the bodies (mitcad#1222).
    const bool profileOver = kind == SelectKind::Profile && !highlight.light && !highlight.inputLines;
    m_context->SetZLayer(object, highlight.light        ? Graphic3d_ZLayerId_Default
                                 : highlight.inputLines ? m_inputLineSightLayer
                                 : profileOver          ? profileHighlightLayer()
                                                        : Graphic3d_ZLayerId_Top);
    if (profileOver) {
      m_context->SetDisplayPriority(object, Graphic3d_DisplayPriority_Above);
      m_profileHighlights.push_back(object);
    }
  }
  m_highlights.push_back(object);
  if (!onBody.empty()) {
    // In the top layer on a body: named with the bodies before the next
    // frame (mitcad#5399), with the width of the line it draws (an edge's,
    // or its faces' boundaries'; none drawn: one pixel).
    const occ::handle<Prs3d_Drawer>& lineDrawer = object->Attributes();
    double lineWidth = 1.0;
    if (mode == AIS_Shaded) {
      if (lineDrawer->FaceBoundaryDraw() && !lineDrawer->FaceBoundaryAspect().IsNull()) {
        lineWidth = lineDrawer->FaceBoundaryAspect()->Aspect()->Width();
      }
    } else if (!lineDrawer->WireAspect().IsNull()) {
      lineWidth = lineDrawer->WireAspect()->Aspect()->Width();
    }
    m_stencilHighlights.push_back({object, onBody, lineWidth});
    m_bodyStencilDirty = true;
  }
  if (wantsSelectionThrough(highlight)) {
    drawSelectionThrough(highlight, lines); // mitcad#1956
  }
}

void OcctViewer::liftOutlinePickLine(const occ::handle<AIS_Shape>& object) {
  m_outlinePickLines.emplace_back(object, object->LocalTransformation());
  m_outlinePickLift.clear(); // placed for the camera before the next frame
  updateOutlinePickLift();
}

void OcctViewer::updateOutlinePickLift() {
  if (m_outlinePickLines.empty() || m_view.IsNull() || m_view->Window().IsNull()) {
    return;
  }
  int width = 0;
  int height = 0;
  m_view->Window()->Size(width, height);
  const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
  if (height <= 0 || camera.IsNull()) {
    return;
  }
  // A device pixel's size in the scene at the camera's centre, the lift in
  // logical pixels times the ratio; toward the eye along the view, so that
  // the lines keep their place on the screen.
  const double pixel = camera->ViewDimensions().Y() / height;
  const double lift = kOutlinePickLift * lineRatio() * pixel;
  const gp_Vec toEye = gp_Vec(camera->Direction()).Reversed() * lift;
  const QString key =
      QStringLiteral("%1 %2 %3").arg(toEye.X(), 0, 'g', 9).arg(toEye.Y(), 0, 'g', 9).arg(toEye.Z(), 0, 'g', 9);
  if (key == m_outlinePickLift) {
    return;
  }
  m_outlinePickLift = key;
  gp_Trsf move;
  move.SetTranslation(toEye);
  for (const auto& [object, own] : m_outlinePickLines) {
    object->SetLocalTransformation(move * own);
  }
  // Logged when the lines change, or the lift by a tenth or more (a zoom),
  // not on every frame of a turn or a zoom.
  const double loggedLift = m_loggedOutlinePickLiftMm;
  if (m_outlinePickLines.size() != m_loggedOutlinePickLines || loggedLift <= 0.0 ||
      std::abs(lift - loggedLift) > 0.1 * loggedLift) {
    m_loggedOutlinePickLines = m_outlinePickLines.size();
    m_loggedOutlinePickLiftMm = lift;
    qDebug().noquote() << QStringLiteral("View outline picks lifted: %1 lines by %2 mm")
                              .arg(m_outlinePickLines.size())
                              .arg(lift, 0, 'f', 3);
  }
}

bool OcctViewer::isOutlinePickLine(const HighlightDisplay& highlight) {
  // Lines only (AF3b P4): an edge, a sketch curve, a construction curve
  // drawn as an edge; a face or profile picked as an area keeps its look.
  return highlight.outline && !highlight.inputLines && !highlight.hoverLook && !highlight.light &&
         (highlight.item.kind == SelectKind::Edge || highlight.item.kind == SelectKind::SketchCurve ||
          isFeatureCurve(highlight.item));
}

bool OcctViewer::wantsSelectionThrough(const HighlightDisplay& highlight) const {
  // A light tint, a command's faint whole body (mitcad#2069: its copy lay
  // over the command's preview), a feature's input lines, a hover look and
  // an item inspected through what hides it have their own look through
  // the bodies, or none on purpose.
  if (!m_selectionThroughBodies || highlight.shape.IsNull() || highlight.light || highlight.faintWhole ||
      highlight.noThroughCopy || highlight.inputLines || highlight.hoverLook || highlight.throughSolid) {
    return false;
  }
  switch (highlight.item.kind) {
  case SelectKind::Face:
  case SelectKind::Feature:
  case SelectKind::Edge:
  case SelectKind::Vertex:
  case SelectKind::SketchCurve:
  case SelectKind::SketchPoint:
  case SelectKind::Body:
  case SelectKind::Component:
    return true;
  case SelectKind::Profile:
    // While an input takes profiles its highlight is drawn through the
    // bodies itself (profileHighlightLayer).
    return !m_profilesFirst;
  default:
    // Planes, axes and points of the origin and datums: drawn over the
    // bodies' depth as before.
    return false;
  }
}

void OcctViewer::drawSelectionThrough(const HighlightDisplay& highlight, const ViewEdges* lines) {
  const SelectKind kind = highlight.item.kind;
  const bool whole = kind == SelectKind::Body || kind == SelectKind::Component;
  if (whole && !BRepTools::Triangulation(highlight.shape, Precision::Infinite(), true)) {
    // A whole body with a face no job meshed: no copy, rather than one
    // meshed here.
    return;
  }
  // From the same polylines as its highlight (fineShape), so that it lies
  // on the highlight where nothing hides it.
  // A sketch curve's with its dashes laid on the curve, as the curve's own
  // copy through the bodies (mitcad#3076).
  occ::handle<AIS_Shape> through;
  if (whole) {
    through = new AIS_Shape(highlight.shape);
  } else if (kind == SelectKind::SketchCurve) {
    through = new SketchDashLines(highlight.shape);
  } else {
    through = fineShape(highlight.shape, lines);
  }
  int mode = AIS_WireFrame;
  if (whole) {
    // A whole body: its faces only, faint, from the triangles its job
    // made; no lines, so that its own back edges do not show through it. In
    // the highlight's fill, as its faces in sight (Selected face color,
    // mitcad#4295). See-through, not blended in place as the lines are: its
    // layer writes depth for what is not (m_selectionThroughFillLayer).
    through->SetColor(occtColor(highlight.fill()));
    through->SetMaterial(litFillMaterial(0.0f, m_selectionFillReflectance)); // mitcad#5422
    through->SetTransparency(kSelectionThroughFillTransparency);
    through->Attributes()->SetFaceBoundaryDraw(false);
    mode = AIS_Shaded;
  } else if (kind == SelectKind::SketchPoint || kind == SelectKind::Vertex) {
    // A point: its selected ball, faint (as the sketches' copies fade
    // their markers).
    const double ratio = devicePixelRatioF();
    QImage image = sketch::pointBallImage(highlight.color, ratio).convertToFormat(QImage::Format_ARGB32);
    for (int row = 0; row < image.height(); ++row) {
      auto* pixels = reinterpret_cast<QRgb*>(image.scanLine(row));
      for (int column = 0; column < image.width(); ++column) {
        const QRgb pixel = pixels[column];
        pixels[column] = qRgba(qRed(pixel), qGreen(pixel), qBlue(pixel),
                               static_cast<int>(std::lround(qAlpha(pixel) * kSelectionThroughOpacity)));
      }
    }
    setPointImage(through, sketchMarkerImage(sketch::pointBallKey(highlight.color, ratio) +
                                                 QStringLiteral(" through"),
                                             image));
  } else {
    // A face's or a region's boundary, an edge, a curve: dashed in the
    // selection's colour, faint, blended in place; no lines across the
    // faces (drawHidden).
    // A sketch curve's in its own pattern, laid on it (mitcad#3076).
    // A milling outline pick's (AF3b P4) wider and stronger, in its colour.
    const bool outline = isOutlinePickLine(highlight);
    const Quantity_Color color = occtColor(outline ? outlinePickColor(highlight.color) : highlight.color);
    const double width = (outline ? kOutlinePickThroughWidth : kSelectionThroughWidth) * lineRatio();
    if (kind == SelectKind::SketchCurve) {
      const Aspect_TypeOfLine own = sketchCurveLineType(highlight.item);
      setEdgeStyle(through, color, width);
      setSketchDash(through, sketchDashOf(own == Aspect_TOL_SOLID ? Aspect_TOL_DASH : own), width);
    } else {
      setEdgeStyle(through, color, width, Aspect_TOL_DASH);
    }
    setLineOpacity(through, outline ? kOutlinePickThroughOpacity : kSelectionThroughOpacity);
    const occ::handle<Prs3d_Drawer>& drawer = through->Attributes();
    drawer->SetUIsoAspect(new Prs3d_IsoAspect(color, Aspect_TOL_DASH, 1.0, 0));
    drawer->SetVIsoAspect(new Prs3d_IsoAspect(color, Aspect_TOL_DASH, 1.0, 0));
  }
  // Lines and points from the edges' polylines, a body's faces from its
  // job's triangles: nothing is meshed for a copy (a wireframe needs no
  // triangulation, a whole body has one on every face, checked above).
  through->Attributes()->SetAutoTriangulation(false);
  // What the section analysis or Hide Above Sketch cuts away has no copy;
  // a sketch's own items are drawn whole, as the sketch is.
  const bool sketchItem =
      kind == SelectKind::Profile || kind == SelectKind::SketchCurve || kind == SelectKind::SketchPoint;
  if (!m_sectionClip.IsNull() && !sketchItem) {
    through->AddClipPlane(m_sectionClip);
  }
  display(through, mode, PickInfo(), false);
  m_context->SetZLayer(through, whole ? m_selectionThroughFillLayer : m_selectionThroughLayer);
  m_highlights.push_back(through);
  ++m_selectionThroughCopies;
  m_selectionThroughItems << selectionThroughName(highlight.item);
}

void OcctViewer::setSelectionThroughBodies(bool on) {
  if (on == m_selectionThroughBodies) {
    return;
  }
  m_selectionThroughBodies = on;
  // The highlights drawn again, with their copies or without.
  setHighlights(m_shownHighlights);
}

void OcctViewer::logSelectionThrough() {
  QString line;
  if (!m_selectionThroughBodies) {
    line = QStringLiteral("off");
  } else if (m_selectionThroughItems.isEmpty()) {
    line = QStringLiteral("none");
  } else {
    // The first items by name, the rest counted (a large selection's).
    constexpr qsizetype kNamed = 8;
    QStringList named = m_selectionThroughItems.mid(0, kNamed);
    if (m_selectionThroughItems.size() > kNamed) {
      named << QStringLiteral("%1 more").arg(m_selectionThroughItems.size() - kNamed);
    }
    // Nothing is meshed for the copies (drawSelectionThrough).
    line = QStringLiteral("%1; %2 copies, nothing meshed")
               .arg(named.join(QStringLiteral(", ")))
               .arg(m_selectionThroughCopies);
  }
  if (line != m_loggedSelectionThrough) {
    m_loggedSelectionThrough = line;
    qDebug().noquote() << QStringLiteral("Selection through the bodies: %1").arg(line);
  }
}

void OcctViewer::setPreview(const TopoDS_Shape& shape, PreviewStyle style) {
  if (!m_preview.IsNull()) {
    m_context->Remove(m_preview, false);
    m_preview.Nullify();
  }
  // The guide beside it goes with it (mitcad#1979): its owner sets it
  // again after the preview.
  if (!m_previewGuide.IsNull()) {
    m_context->Remove(m_previewGuide, false);
    m_previewGuide.Nullify();
  }
  // So does a cut's tool's outline (mitcad#6251).
  if (!m_previewReach.IsNull()) {
    m_context->Remove(m_previewReach, false);
    m_previewReach.Nullify();
  }
  // So do the coloured edges beside it (mitcad#2521).
  for (const occ::handle<AIS_Shape>& edges : m_previewEdges) {
    m_context->Remove(edges, false);
  }
  m_previewEdges.clear();
  // And the part of it drawn stronger (mitcad#5423).
  if (!m_previewEmphasis.IsNull()) {
    m_context->Remove(m_previewEmphasis, false);
    m_previewEmphasis.Nullify();
  }
  m_previewInterference = style == PreviewStyle::Interference;
  // So does Measure's readout (mitcad#3551).
  if (m_measureReadoutOverlay != nullptr) {
    setMeasureReadout(MeasureReadout(), MeasureReadoutActions());
  }
  // A measurement's dimension line and end marks are an optional overlay:
  // drawn and logged from their usable parts only, so that an edge without
  // a curve cannot take Measure down; its values stay in the panel
  // (mitcad#2989).
  const TopoDS_Shape drawn = style == PreviewStyle::MeasurementWire && !shape.IsNull()
                                 ? usableMeasurementShape(shape, QStringLiteral("measurement wire"))
                                 : shape;
  if (!drawn.IsNull()) {
    m_preview = new AIS_Shape(drawn);
    // A tool the preview's job meshed (DisplayMeshes, a stand-in in the
    // interactive tier, mitcad#635) is drawn from those triangulations
    // only: never meshed again here, on the UI thread, also where a face
    // failed (mitcad#589).
    if (hasAnyTriangulation(drawn)) {
      m_preview->Attributes()->SetAutoTriangulation(false);
    }
    m_previewMode = style == PreviewStyle::Failed || style == PreviewStyle::MeasurementWire ||
                            style == PreviewStyle::Curve
                        ? AIS_WireFrame
                        : AIS_Shaded;
    if (style == PreviewStyle::Curve) {
      // As styleDatum draws the finished curve (SelectKind::Feature), over
      // the picked curves (mitcad#1496).
      setEdgeStyle(m_preview, kAxisColor, 2.0, Aspect_TOL_SOLID);
      m_context->Display(m_preview, AIS_WireFrame, -1, false);
      m_context->SetZLayer(m_preview, Graphic3d_ZLayerId_Top);
    } else if (style == PreviewStyle::MeasurementWire) {
      // A plane-gap dimension can lie entirely inside a stepped solid.
      // Keep this temporary, non-selectable guide above the body's depth.
      setEdgeStyle(m_preview, viewRole(ColorRole::SketchDimension, m_backgroundDark), 2.0);
      // Its end marks (the vertices on no edge, mitcad#1979) as balls of
      // its colour, over a guide that runs on through them.
      setPointStyle(m_preview, viewRole(ColorRole::SketchDimension, m_backgroundDark), Aspect_TOM_BALL, 2.0);
      m_preview->SetTransparency(0.0);
      m_context->Display(m_preview, AIS_WireFrame, -1, false);
      m_context->SetZLayer(m_preview, Graphic3d_ZLayerId_Topmost);
    } else if (style == PreviewStyle::Failed) {
      // The error's dashed outline, never the cut's fill (mitcad#1041).
      setEdgeStyle(m_preview, viewRole(ColorRole::PreviewFailed, m_backgroundDark), 2.0, Aspect_TOL_DASH);
      m_context->Display(m_preview, AIS_WireFrame, -1, false);
    } else if (style == PreviewStyle::Datum) {
      // Stronger than the planes picked as its references, which are drawn
      // light (mitcad#446), and in front of them.
      setEdgeStyle(m_preview, kPreviewColor, 2.5);
      m_preview->SetMaterial(flatMaterial(0.0f));
      m_preview->SetTransparency(kDatumPreviewTransparency);
      const occ::handle<Prs3d_Drawer>& drawer = m_preview->Attributes();
      drawer->SetFaceBoundaryDraw(true);
      drawer->SetFaceBoundaryAspect(new Prs3d_LineAspect(kPreviewColor, Aspect_TOL_SOLID, 2.5));
      m_context->Display(m_preview, AIS_Shaded, -1, false);
      m_context->SetZLayer(m_preview, Graphic3d_ZLayerId_Top);
      // For UI tests, once.
      static bool logged = false;
      if (!logged) {
        logged = true;
        qDebug().noquote() << QStringLiteral("Preview datum drawn: transparency %1, picked planes %2")
                                  .arg(kDatumPreviewTransparency)
                                  .arg(kPickedPlaneTransparency);
      }
    } else if (style == PreviewStyle::ExtendedTool) {
      // Faces through the bodies, light enough to see the cut and the
      // bodies behind it; their outline marks where the tool ends.
      setEdgeStyle(m_preview, kExtendedToolColor, 1.5);
      m_preview->SetMaterial(flatMaterial(0.0f));
      m_preview->SetTransparency(kExtendedToolTransparency);
      const occ::handle<Prs3d_Drawer>& drawer = m_preview->Attributes();
      drawer->SetFaceBoundaryDraw(true);
      drawer->SetFaceBoundaryAspect(new Prs3d_LineAspect(kExtendedToolColor, Aspect_TOL_SOLID, 1.5));
      // The cut faces of the pieces lie on the tool: pull it towards the
      // viewer so that it wins the depth test there.
      drawer->ShadingAspect()->Aspect()->SetPolygonOffsets(Aspect_POM_Fill, -1.0f, -2.0f);
      logPreviewLook(QStringLiteral("extended tool"), m_cullSeeThrough && cullHiddenBackFaces(m_preview));
      m_context->Display(m_preview, AIS_Shaded, -1, false);
    } else if (style == PreviewStyle::Interference) {
      // An overlap lies inside both bodies by definition: drawn against
      // their depth it showed only as a thin rim where its faces meet
      // theirs (mitcad#5423). In the topmost layer, which clears the depth
      // of the bodies, it is seen through them from every side, the
      // overlaps still hiding one another; strong, with its boundary in
      // the same role.
      const Quantity_Color red = viewRole(ColorRole::Interference, m_backgroundDark);
      m_preview->SetColor(red);
      m_preview->SetMaterial(flatMaterial(0.0f));
      m_preview->SetTransparency(kInterferenceTransparency);
      const occ::handle<Prs3d_Drawer>& drawer = m_preview->Attributes();
      drawer->SetFaceBoundaryDraw(true);
      drawer->SetFaceBoundaryAspect(new Prs3d_LineAspect(red, Aspect_TOL_SOLID, 2.0));
      // Closed, without its back faces (mitcad#1575, cullHiddenBackFaces).
      logPreviewLook(QStringLiteral("interference"), m_cullSeeThrough && cullHiddenBackFaces(m_preview));
      m_context->Display(m_preview, AIS_Shaded, -1, false);
      m_context->SetZLayer(m_preview, Graphic3d_ZLayerId_Topmost);
      qDebug().noquote() << QStringLiteral("View interference drawn over the bodies: transparency %1, topmost %2")
                                .arg(m_preview->Transparency())
                                .arg(m_preview->ZLayer() == Graphic3d_ZLayerId_Topmost);
    } else {
      m_preview->SetColor(style == PreviewStyle::Remove ? kCutPreviewColor : kPreviewColor);
      m_preview->SetTransparency(0.5);
      // A Join/Cut tool shares faces with the previewed body (the walls of a
      // cut hole); pull it towards the viewer so it wins the depth test there.
      // A cut's tool also over the picked faces' highlights, which lie in
      // the top layer just in front of their faces (-4): the material it
      // removes reads red there, not blue under the highlight of the face
      // a hole is placed on (mitcad#1743). Elsewhere it still hides behind
      // the bodies (the top layer keeps their depth).
      const bool overHighlights = style == PreviewStyle::Remove;
      m_preview->Attributes()->ShadingAspect()->Aspect()->SetPolygonOffsets(Aspect_POM_Fill, -1.0f,
                                                                            overHighlights ? -6.0f : -2.0f);
      // Closed, without its back faces (mitcad#1575, cullHiddenBackFaces).
      logPreviewLook(style == PreviewStyle::Remove ? QStringLiteral("remove") : QStringLiteral("add"),
                     m_cullSeeThrough && cullHiddenBackFaces(m_preview));
      m_context->Display(m_preview, AIS_Shaded, -1, false);
      if (overHighlights) {
        m_context->SetZLayer(m_preview, Graphic3d_ZLayerId_Top);
        m_context->SetDisplayPriority(m_preview, Graphic3d_DisplayPriority_Above);
      }
    }
    if (!m_provisional.IsNull()) {
      // A provisional drag presentation stands in for it (mitcad#636).
      m_context->Erase(m_preview, false);
    }
    if (style == PreviewStyle::MeasurementWire) {
      qDebug().noquote() << QStringLiteral("Preview measurement wire: displayed wireframe %1, transparency %2, topmost %3")
          .arg(m_context->IsDisplayed(m_preview, AIS_WireFrame))
          .arg(m_preview->Transparency())
          .arg(m_preview->ZLayer() == Graphic3d_ZLayerId_Topmost);
      // Its lines between the measured points and its end marks
      // (mitcad#1979).
      int marks = 0;
      const QString lines = measurementWireLines(drawn, marks);
      qDebug().noquote() << QStringLiteral("Preview measurement wire lines: %1; end marks %2").arg(lines).arg(marks);
    }
  }
  sceneChanged();
}

void OcctViewer::setPreviewEmphasis(const TopoDS_Shape& shape) {
  if (!m_previewEmphasis.IsNull()) {
    m_context->Remove(m_previewEmphasis, false);
    m_previewEmphasis.Nullify();
  }
  const bool on = !shape.IsNull() && m_previewInterference && !m_preview.IsNull();
  if (on) {
    // The part opaque, in front of the rest of the preview where the two
    // coincide, its boundary wider; never picked.
    const Quantity_Color red = viewRole(ColorRole::Interference, m_backgroundDark);
    m_previewEmphasis = new AIS_Shape(shape);
    if (hasAnyTriangulation(shape)) {
      m_previewEmphasis->Attributes()->SetAutoTriangulation(false);
    }
    m_previewEmphasis->SetColor(red);
    m_previewEmphasis->SetMaterial(flatMaterial(0.0f));
    m_previewEmphasis->SetTransparency(0.0);
    const occ::handle<Prs3d_Drawer>& drawer = m_previewEmphasis->Attributes();
    drawer->SetFaceBoundaryDraw(true);
    drawer->SetFaceBoundaryAspect(new Prs3d_LineAspect(red, Aspect_TOL_SOLID, 3.0));
    drawer->ShadingAspect()->Aspect()->SetPolygonOffsets(Aspect_POM_Fill, -1.0f, -4.0f);
    m_context->Display(m_previewEmphasis, AIS_Shaded, -1, false);
    m_context->Deactivate(m_previewEmphasis);
    m_context->SetZLayer(m_previewEmphasis, Graphic3d_ZLayerId_Topmost);
    m_context->SetDisplayPriority(m_previewEmphasis, Graphic3d_DisplayPriority_Above);
  }
  // The other overlaps fainter meanwhile.
  if (m_previewInterference && !m_preview.IsNull()) {
    const float transparency = on ? kInterferenceFaintTransparency : kInterferenceTransparency;
    if (std::abs(m_preview->Transparency() - static_cast<double>(transparency)) > 1e-6) {
      m_context->SetTransparency(m_preview, transparency, false);
    }
  }
  qDebug().noquote() << (on ? QStringLiteral("View interference emphasis: on, others at transparency %1")
                                  .arg(m_preview->Transparency())
                            : QStringLiteral("View interference emphasis: none"));
  sceneChanged();
}

void OcctViewer::setPreviewGuide(const TopoDS_Shape& shape) {
  if (!m_previewGuide.IsNull()) {
    m_context->Remove(m_previewGuide, false);
    m_previewGuide.Nullify();
  }
  // Its usable parts only, as the main distance's (mitcad#2989).
  const TopoDS_Shape drawn = shape.IsNull() ? shape : usableMeasurementShape(shape, QStringLiteral("measurement guide"));
  if (!drawn.IsNull()) {
    m_previewGuide = new AIS_Shape(drawn);
    // Dashed and thinner than the main distance's solid line, in the same
    // colour; the top layer keeps the bodies' depth, so the main distance
    // in the topmost layer is drawn over it where the two coincide.
    setEdgeStyle(m_previewGuide, viewRole(ColorRole::SketchDimension, m_backgroundDark), 1.5, Aspect_TOL_DASH);
    m_context->Display(m_previewGuide, AIS_WireFrame, -1, false);
    m_context->SetZLayer(m_previewGuide, Graphic3d_ZLayerId_Top);
    int marks = 0;
    const QString lines = measurementWireLines(drawn, marks);
    qDebug().noquote() << QStringLiteral("Preview measurement guide: %1, displayed wireframe %2, top layer %3; lines: %4")
                              .arg(lineTypeName(m_previewGuide->Attributes()->WireAspect()->Aspect()->LineType()))
                              .arg(m_context->IsDisplayed(m_previewGuide, AIS_WireFrame))
                              .arg(m_previewGuide->ZLayer() == Graphic3d_ZLayerId_Top)
                              .arg(lines);
  }
  sceneChanged();
}

void OcctViewer::setPreviewReach(const TopoDS_Shape& shape) {
  if (!m_previewReach.IsNull()) {
    m_context->Remove(m_previewReach, false);
    m_previewReach.Nullify();
  }
  QString look = QStringLiteral("none");
  if (!shape.IsNull()) {
    m_previewReach = new AIS_Shape(shape);
    if (hasAnyTriangulation(shape)) {
      m_previewReach->Attributes()->SetAutoTriangulation(false); // as setPreview
    }
    // Its edges only, in the neutral colour of the dimension guides: no
    // lines across round faces, never the cut's red (mitcad#6251). In the
    // topmost layer, as most of a through cut's tool lies inside bodies.
    const Quantity_Color color = viewRole(ColorRole::SketchDimension, m_backgroundDark);
    setEdgeStyle(m_previewReach, color, 1.5, Aspect_TOL_DASH);
    const occ::handle<Prs3d_Drawer>& drawer = m_previewReach->Attributes();
    drawer->SetUIsoAspect(new Prs3d_IsoAspect(color, Aspect_TOL_DASH, 1.0, 0));
    drawer->SetVIsoAspect(new Prs3d_IsoAspect(color, Aspect_TOL_DASH, 1.0, 0));
    setLineOpacity(m_previewReach, kCutReachOpacity);
    m_context->Display(m_previewReach, AIS_WireFrame, -1, false);
    m_context->SetZLayer(m_previewReach, Graphic3d_ZLayerId_Topmost);
    look = QStringLiteral("%1, opacity %2, topmost %3")
               .arg(lineTypeName(m_previewReach->Attributes()->WireAspect()->Aspect()->LineType()))
               .arg(kCutReachOpacity)
               .arg(m_previewReach->ZLayer() == Graphic3d_ZLayerId_Topmost);
    if (!m_provisional.IsNull()) {
      m_context->Erase(m_previewReach, false); // a drag's stand-in is drawn instead (mitcad#636)
    }
  }
  if (look != m_loggedPreviewReach) {
    m_loggedPreviewReach = look;
    qDebug().noquote() << QStringLiteral("View cut reach: %1").arg(look);
  }
  sceneChanged();
}

void OcctViewer::setPreviewEdges(const std::vector<std::pair<TopoDS_Shape, ColorRole>>& edges) {
  for (const occ::handle<AIS_Shape>& drawn : m_previewEdges) {
    m_context->Remove(drawn, false);
  }
  m_previewEdges.clear();
  QStringList logged;
  for (const auto& [shape, role] : edges) {
    if (shape.IsNull()) {
      continue;
    }
    occ::handle<AIS_Shape> drawn = new AIS_Shape(shape);
    setEdgeStyle(drawn, viewRole(role, m_backgroundDark), 3.0);
    m_context->Display(drawn, AIS_WireFrame, -1, false);
    m_context->Deactivate(drawn);
    m_context->SetZLayer(drawn, Graphic3d_ZLayerId_Top);
    m_previewEdges.push_back(drawn);
    // A compound's items (Continuity Analysis' edges, one polyline each),
    // else the shape's edges.
    int count = 0;
    if (shape.ShapeType() == TopAbs_COMPOUND) {
      for (TopoDS_Iterator it(shape); it.More(); it.Next()) {
        ++count;
      }
    } else {
      for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
        ++count;
      }
    }
    logged << QStringLiteral("%1 %2").arg(colorRoleName(role)).arg(count);
  }
  qDebug().noquote() << QStringLiteral("Preview colored edges: %1")
                            .arg(logged.isEmpty() ? QStringLiteral("none") : logged.join(QStringLiteral(", ")));
  sceneChanged();
}

void OcctViewer::logFirstFrame(const QString& what, const QElapsedTimer& started) {
  m_firstFrameOf = what;
  m_firstFrameClock = started;
  update();
}

void OcctViewer::setSketchPreview(const TopoDS_Shape& shape) {
  if (!m_sketchPreview.IsNull()) {
    m_context->Remove(m_sketchPreview, false);
    m_sketchPreview.Nullify();
  }
  if (!shape.IsNull()) {
    m_sketchPreview = new AIS_Shape(shape);
    m_sketchPreview->SetColor(kSketchColor);
    m_sketchPreview->SetWidth(2.0);
    m_context->Display(m_sketchPreview, AIS_WireFrame, -1, false);
    m_context->SetZLayer(m_sketchPreview, Graphic3d_ZLayerId_Top);
  }
  sceneChanged();
}

// ---------------------------------------------------------------------------
// Picking

void OcctViewer::setPickFilter(SelectFilter filter, std::function<bool(const SelectionItem&)> test) {
  m_filter = filter;
  m_expandedFilter = filter;
  m_scoped = false;
  m_pickTest = nullptr;
  m_clickPickedNothing = false; // a click before the filter refused nothing of it
  if (test) {
    m_pickTest = [test = std::move(test)](const SelectionItem& item, const PickCase&) { return test(item); };
  }
  m_context->ClearSelected(false);
  m_context->ClearDetected(false);
  activateAllPicking();
  sceneChanged();
}

void OcctViewer::setPickScope(SelectFilter kinds, SelectFilter expanded, PickTest test) {
  m_filter = kinds;
  m_expandedFilter = kinds | expanded;
  m_scoped = true;
  m_pickTest = std::move(test);
  m_clickPickedNothing = false; // a click before the scope refused nothing of it
  // A scope set while Shift is down (a key that came before) picks as Shift
  // says now.
  m_shiftHeld = QGuiApplication::keyboardModifiers().testFlag(Qt::ShiftModifier);
  m_context->ClearSelected(false);
  m_context->ClearDetected(false);
  ResetPreviousMoveTo();
  activateAllPicking();
  sceneChanged();
}

void OcctViewer::setUnselectable(const Selection& items) {
  QSet<QString> keys;
  QStringList occurrences;
  QStringList described;
  for (const SelectionItem& item : items) {
    // A whole occurrence (mitcad#3292): all it places, the occurrences
    // inside it too.
    if (item.kind == SelectKind::Component && item.owner.isEmpty()) {
      if (!item.occurrence.isEmpty()) {
        keys.insert(item.occurrence + QLatin1Char('\n'));
        occurrences << item.occurrence;
        described << QStringLiteral("occurrence %1").arg(item.occurrence);
      }
      continue;
    }
    keys.insert(item.occurrence + QLatin1Char('\n') + item.owner);
    described << (item.occurrence.isEmpty() ? item.owner
                                            : QStringLiteral("%1 in %2").arg(item.owner, item.occurrence));
  }
  if (keys == m_unselectable) {
    return;
  }
  m_unselectable = keys;
  m_unselectableOccurrences = occurrences;
  described.sort();
  qDebug().noquote() << QStringLiteral("Unselectable in the view: %1")
                            .arg(described.isEmpty() ? QStringLiteral("none") : described.join(QStringLiteral(", ")));
  // What is under the pointer now is picked again with them left out.
  m_context->ClearDetected(false);
  ResetPreviousMoveTo();
  requestFrame();
}

bool OcctViewer::unselectable(const SelectionItem& item) const {
  if (m_unselectable.isEmpty()) {
    return false;
  }
  // The sketch being edited stays pickable: its own curves and points are
  // what sketch mode works on.
  if (!m_throughSketch.isEmpty() && item.owner == m_throughSketch) {
    return false;
  }
  // Inside an occurrence left out whole (mitcad#3292): anything it places
  // (a body's face, edge or vertex, the body, a sketch's profile, curve or
  // point, the component's own highlight), also through the occurrences
  // inside it. The other occurrences of its component stay as they are.
  if (!item.occurrence.isEmpty()) {
    for (const QString& path : m_unselectableOccurrences) {
      if (item.occurrence == path ||
          (item.occurrence.size() > path.size() && item.occurrence.startsWith(path) &&
           item.occurrence.at(path.size()) == QLatin1Char('/'))) {
        return true;
      }
    }
  }
  if (item.owner.isEmpty()) {
    return false;
  }
  return m_unselectable.contains(item.occurrence + QLatin1Char('\n') + item.owner);
}

void OcctViewer::setPickingSuspended(bool suspended, bool sceneStays) {
  if (m_pickingSuspended == suspended) {
    return;
  }
  m_pickingSuspended = suspended;
  const bool hovered = m_context->HasDetected() || !m_hoveredOwner.IsNull();
  if (suspended) {
    closePickList(QStringLiteral("picking suspended")); // a job owns the design (mitcad#1703)
  }
  m_context->ClearDetected(false);
  ResetPreviousMoveTo();
  // A job that changes nothing shown (the selection card's reads) needs a
  // frame only where a hover goes, or comes back: one taken away as picking
  // stopped, or refused since (acceptsOwner). Without one, the frame drew the
  // same again, twice for each selection (mitcad#6488).
  if (suspended) {
    m_hoverMissed = hovered;
  }
  if (!sceneStays || hovered || (!suspended && m_hoverMissed)) {
    requestFrame();
  }
  if (!suspended && m_suspendedClick) {
    // After what the job's end brings (a preview drawn) is in the view.
    QTimer::singleShot(0, this, [this] { takeSuspendedClick(); });
  }
}

SelectFilter OcctViewer::activeKinds() const {
  return m_scoped && (m_shiftHeld || m_contextPick) ? m_expandedFilter : m_filter;
}

void OcctViewer::setShiftHeld(bool held, bool hover) {
  if (held == m_shiftHeld) {
    return;
  }
  m_shiftHeld = held;
  if (!m_scoped) {
    return;
  }
  if (m_expandedFilter != m_filter) {
    activateAllPicking();
  }
  // What lies under the pointer is found again with the scope as Shift
  // makes it, also for a click at the same place.
  m_context->ClearDetected(false);
  ResetPreviousMoveTo();
  emit shiftChanged(held);
  if (hover && underMouse() && PressedMouseButtons() == Aspect_VKeyMouse_NONE && !m_view->Window().IsNull()) {
    UpdateMousePosition(LastMousePosition(), Aspect_VKeyMouse_NONE,
                        viewFlags(QGuiApplication::keyboardModifiers()), false);
  }
  requestFrame();
}

void OcctViewer::applyDeferredShiftRelease() {
  if (!m_shiftReleaseDeferred || m_pointerInputPending) {
    return;
  }
  m_shiftReleaseDeferred = false;
  // After the frame (not inside it): the release, unless Shift is down
  // again by then.
  QMetaObject::invokeMethod(
      this,
      [this] {
        if (!m_shiftReleaseDeferred && !QGuiApplication::keyboardModifiers().testFlag(Qt::ShiftModifier)) {
          setShiftHeld(false, true);
        }
      },
      Qt::QueuedConnection);
}

bool OcctViewer::eventFilter(QObject* watched, QEvent* event) {
  // The orientation cube's move (mitcad#3347): Space over its corner, a
  // press on its handle or with Space held, the drag and its end.
  if (cubeMoveEvent(watched, event)) {
    return true;
  }
  const QEvent::Type type = event->type();
  if (m_pointerMove && (type == QEvent::KeyPress || type == QEvent::KeyRelease)) {
    // A pointer move gesture's keys changed (mitcad#2784): it ends where it
    // got to, and the next move begins the gesture of the keys held then.
    const auto* key = static_cast<const QKeyEvent*>(event);
    const int code = key->key();
    if (!key->isAutoRepeat() && (code == Qt::Key_Shift || code == Qt::Key_Control || code == Qt::Key_Alt ||
                                 code == Qt::Key_AltGr || code == Qt::Key_Meta)) {
      endPointerMove();
    }
  }
  if (headlessUiTest() && watched == parentWidget() &&
      (type == QEvent::Resize || type == QEvent::Show || type == QEvent::LayoutRequest)) {
    // The parent's layout places the hidden view after this event.
    QTimer::singleShot(0, this, &OcctViewer::logHeadlessViewArea);
  }
  if (type == QEvent::Paint && m_navigationState.active() && watched != this && watched->isWidgetType() &&
      isAncestorOf(static_cast<QWidget*>(watched))) {
    // A widget over the view painted while it is navigated (mitcad#768).
    ++m_navigationRepaints;
    const QString name = watched->objectName().isEmpty()
                             ? QString::fromLatin1(watched->metaObject()->className())
                             : watched->objectName();
    if (!m_navigationRepainted.contains(name)) {
      m_navigationRepainted << name;
    }
  }
  if (m_scoped && (type == QEvent::KeyPress || type == QEvent::KeyRelease)) {
    const auto* key = static_cast<const QKeyEvent*>(event);
    if (key->key() == Qt::Key_Shift && !key->isAutoRepeat() && window() != nullptr &&
        window()->isActiveWindow()) {
      if (type == QEvent::KeyRelease && m_shiftHeld && m_pointerInputPending) {
        // A Shift+click is picked on the next frame (FlushViewEvents in
        // paintGL), with the kinds pickable then: a release read before that
        // frame (input read in one go under load) narrowed the scope first,
        // and the click took the face in front instead of the hidden edge
        // (mitcad#2189). The release waits for that frame.
        m_shiftReleaseDeferred = true;
      } else {
        m_shiftReleaseDeferred = false;
        setShiftHeld(type == QEvent::KeyPress, true);
      }
    }
  } else if (m_scoped && type == QEvent::ApplicationDeactivate) {
    m_shiftReleaseDeferred = false;
    setShiftHeld(false, false); // the release goes to another application
  }
  return QOpenGLWidget::eventFilter(watched, event);
}

void OcctViewer::setHoverColor(const QColor& color) {
  m_inputHover = false;
  m_loggedCommandHover.clear();
  applyHoverColor(color);
}

void OcctViewer::setInputHoverColor(const QColor& color) {
  m_inputHover = true;
  m_loggedCommandHover.clear(); // the next input's hover logged again
  applyHoverColor(color);
}

QColor OcctViewer::hoverColorOver(const occ::handle<AIS_InteractiveObject>& object) const {
  if (!m_inputHover || object.IsNull() || !object->HasColor()) {
    return m_hoverColor;
  }
  Quantity_Color own;
  object->Color(own);
  return readableHoverColor(m_hoverColor, qtColor(own), viewColor(ColorRole::Hover, m_backgroundDark));
}

const occ::handle<Prs3d_Drawer>& OcctViewer::readableHoverStyle(const QColor& color) {
  auto style = m_readableHovers.find(color.rgb());
  if (style == m_readableHovers.end()) {
    // As the view's hover style, in the other colour; the line aspects
    // setHighlightStyle widens its own (as drawBrowserHover's).
    occ::handle<Prs3d_Drawer> look = new Prs3d_Drawer();
    look->SetLink(m_context->HighlightStyle(Prs3d_TypeOfHighlight_Dynamic));
    look->SetOwnLineAspects();
    setHighlightStyle(look, occtColor(color), kHoverTransparency, hoverEdgeWidth(), highlightBoundaryWidth());
    style = m_readableHovers.emplace(color.rgb(), look).first;
  }
  return style->second;
}

void OcctViewer::updateReadableHovers() {
  // Whether a projected curve is wider than the hover's lines: only then is
  // each entity's look read (mitcad#5495).
  const bool projectedWider = projectedStrokeWidth() > highlightEdgeWidth();
  const auto update = [this, projectedWider](const occ::handle<AIS_Shape>& object) {
    const occ::handle<Prs3d_Drawer>& own = object->DynamicHilightAttributes();
    bool ours = own.IsNull();
    for (const auto& [rgb, style] : m_readableHovers) {
      ours = ours || own == style;
    }
    for (const auto& [rgb, style] : m_projectedHovers) {
      ours = ours || own == style;
    }
    if (!ours) {
      return; // a hover style of its own (a sketch point's, mitcad#897)
    }
    const QColor color = hoverColorOver(object);
    // A projected curve wider than the hover's lines: a hover as wide as
    // the curve (Projected line width, mitcad#4536).
    const auto look = projectedWider ? m_sketchEntityLooks.find(object.get()) : m_sketchEntityLooks.end();
    if (look != m_sketchEntityLooks.end() && projectedStroke(look->second)) {
      object->SetDynamicHilightAttributes(projectedHoverStyle(color));
    } else if (color == m_hoverColor) {
      object->SetDynamicHilightAttributes(occ::handle<Prs3d_Drawer>());
    } else {
      object->SetDynamicHilightAttributes(readableHoverStyle(color));
    }
  };
  for (const occ::handle<AIS_Shape>& datum : m_datums) {
    update(datum);
  }
  for (const occ::handle<AIS_Shape>& entity : m_sketchEntities) {
    update(entity);
  }
}

void OcctViewer::logCommandHover() {
  if (!m_inputHover || !qEnvironmentVariableIsSet("MITCAD_LOG_PICKS")) {
    m_loggedCommandHover.clear();
    return;
  }
  QString line = QStringLiteral("nothing");
  const std::optional<SelectionItem> item = m_hoveredOwner.IsNull() ? std::nullopt : itemFor(m_hoveredOwner);
  if (item && !m_context->AutomaticHilight()) {
    // Found but not drawn: the input marks the point instead (mitcad#4114).
    line = QStringLiteral("%1, not highlighted").arg(item->logDescription());
  } else if (item) {
    const occ::handle<AIS_InteractiveObject> object =
        occ::handle<AIS_InteractiveObject>::DownCast(m_hoveredOwner->Selectable());
    // The colour the hover is drawn in: its own style's or the view's.
    QColor drawn = m_hoverColor;
    if (!object.IsNull()) {
      for (const auto& [rgb, style] : m_readableHovers) {
        if (object->DynamicHilightAttributes() == style) {
          drawn = QColor::fromRgb(rgb);
        }
      }
    }
    const QColor hover = viewColor(ColorRole::Hover, m_backgroundDark);
    QString role = QStringLiteral("Hover, lighter");
    if (drawn.rgb() == m_hoverColor.rgb()) {
      role = QStringLiteral("the input's color");
    } else if (drawn.rgb() == hover.rgb()) {
      role = QStringLiteral("Hover");
    } else if (drawn.lightness() < hover.lightness()) {
      role = QStringLiteral("Hover, darker");
    }
    line = QStringLiteral("%1 in %2").arg(item->logDescription(), role);
    if (!object.IsNull() && object->HasColor()) {
      Quantity_Color own;
      object->Color(own);
      line += QStringLiteral(", %1:1").arg(contrastRatio(drawn, qtColor(own)), 0, 'f', 1);
    }
  }
  if (line != m_loggedCommandHover) {
    m_loggedCommandHover = line;
    qDebug().noquote() << QStringLiteral("Command hover: %1").arg(line);
  }
}

void OcctViewer::applyHoverColor(const QColor& color) {
  // Whole objects (Dynamic) and faces, edges and vertices (LocalDynamic).
  for (const Prs3d_TypeOfHighlight type :
       {Prs3d_TypeOfHighlight_Dynamic, Prs3d_TypeOfHighlight_LocalDynamic}) {
    // While an outline pick is open its edges as wide as the picks' (AF3b P4).
    setHighlightStyle(m_context->HighlightStyle(type), occtColor(color), kHoverTransparency, hoverEdgeWidth(),
                      highlightBoundaryWidth());
  }
  if (!m_sketchPointHover.IsNull()) {
    setHighlightStyle(m_sketchPointHover, occtColor(color), kHoverTransparency, highlightEdgeWidth(),
                      highlightBoundaryWidth());
    m_sketchPointHover->SetZLayer(m_sketchPointLayer);
  }
  styleProfileHovers(color); // no more opaque than the regions (mitcad#4496)
  if (!m_originPlaneHover.IsNull()) {
    setHighlightStyle(m_originPlaneHover, occtColor(color), kHoverTransparency, highlightEdgeWidth(),
                      highlightBoundaryWidth());
    m_originPlaneHover->SetZLayer(m_originPlaneLayer);
  }
  m_hoverColor = color;
  // The colours put in its place over objects it is not readable on
  // (setInputHoverColor, mitcad#3180), at the widths now, and which
  // objects take them.
  for (const auto& [rgb, style] : m_readableHovers) {
    setHighlightStyle(style, occtColor(QColor::fromRgb(rgb)), kHoverTransparency, hoverEdgeWidth(),
                      highlightBoundaryWidth());
  }
  updateReadableHovers();
  if (drawnHover() != nullptr) {
    drawBrowserHover(); // in the new colour (mitcad#1022, mitcad#5160)
  }
  if (!m_browserDatumHover.shape.IsNull()) {
    drawBrowserDatumHover();
  }
  // "View hover color: #e040e0 (faces, edges and vertices #e040e0, sketch
  // points #e040e0)" (mitcad#3270): the colour asked for and those OCCT
  // draws the hover of faces, edges, vertices and sketch points with, on
  // every change.
  const QString faces = qtColor(m_context->HighlightStyle(Prs3d_TypeOfHighlight_LocalDynamic)->Color()).name();
  const QString points = m_sketchPointHover.IsNull() ? faces : qtColor(m_sketchPointHover->Color()).name();
  const QString logged = QStringLiteral("%1 (faces, edges and vertices %2, sketch points %3)")
                             .arg(color.name(), faces, points);
  if (logged != m_loggedHoverColor) {
    m_loggedHoverColor = logged;
    qDebug().noquote() << QStringLiteral("View hover color: %1").arg(logged);
  }
  sceneChanged();
}

void OcctViewer::setHoverHighlightShown(bool shown) {
  if (m_context.IsNull() || m_context->AutomaticHilight() == shown) {
    return;
  }
  // The highlight drawn now taken away while OCCT still draws it; the
  // next move finds the item under the mouse again, highlighted or not.
  m_context->ClearDetected(false);
  m_context->SetAutomaticHilight(shown);
  ResetPreviousMoveTo();
  qDebug().noquote() << QStringLiteral("View hover highlight: %1")
                            .arg(shown ? QStringLiteral("shown") : QStringLiteral("hidden"));
  sceneChanged();
}

void OcctViewer::setHoverChain(const TopoDS_Shape& shape) {
  if (!m_hoverChain.IsNull()) {
    m_context->Remove(m_hoverChain, false);
    m_hoverChain.Nullify();
  }
  if (!shape.IsNull()) {
    // As the hover draws a face, edge (setHighlightStyle): faces
    // see-through in a colour light does not change, with their boundaries,
    // and edges opaque, in the top layer, which keeps the scene's depth.
    // Its lines on the bodies' own (fineShape, mitcad#1633).
    m_hoverChain = fineShape(shape);
    // Faces their body's job could not mesh left unfilled, not meshed here
    // (mitcad#4562).
    drawWithoutMeshing(m_hoverChain, unmeshableFaces(shape) == 0);
    const Quantity_Color color = occtColor(m_hoverColor);
    bool faces = false;
    for (TopExp_Explorer it(shape, TopAbs_FACE); it.More() && !faces; it.Next()) {
      faces = true;
    }
    setEdgeStyle(m_hoverChain, color, highlightEdgeWidth());
    if (faces) {
      m_hoverChain->SetMaterial(flatMaterial(0.0f));
      m_hoverChain->SetTransparency(kHoverTransparency);
      m_hoverChain->Attributes()->ShadingAspect()->Aspect()->SetPolygonOffsets(Aspect_POM_Fill, 0.0f, -2.0f);
      m_hoverChain->Attributes()->SetFaceBoundaryDraw(true);
      m_hoverChain->Attributes()->SetFaceBoundaryAspect(
          new Prs3d_LineAspect(color, Aspect_TOL_SOLID, highlightBoundaryWidth()));
    }
    m_context->Display(m_hoverChain, faces ? AIS_Shaded : AIS_WireFrame, -1, false);
    m_context->SetZLayer(m_hoverChain, Graphic3d_ZLayerId_Top);
  }
  sceneChanged();
}

void OcctViewer::setPlanePickCue(bool on) {
  if (on == m_planePickCue) {
    return;
  }
  m_planePickCue = on;
  updatePlaneHoverCue();
}

void OcctViewer::updatePlaneHoverCue() {
  // The plane the hover found (accepts(): the filter's, the input's test
  // and the faces in front of it), while the pick lasts.
  occ::handle<AIS_Shape> plane;
  std::optional<SelectionItem> item;
  if (m_planePickCue && !m_pickingSuspended && !m_hoveredOwner.IsNull()) {
    item = itemFor(m_hoveredOwner);
    if (item && item->kind == SelectKind::Plane) {
      plane = occ::handle<AIS_Shape>::DownCast(m_hoveredOwner->Selectable());
    }
  }
  if (plane == m_planeHoverSource) {
    return;
  }
  if (!m_planeHoverCue.IsNull()) {
    m_context->Remove(m_planeHoverCue, false);
    m_planeHoverCue.Nullify();
  }
  m_planeHoverSource = plane;
  if (!plane.IsNull()) {
    // The plane's square as the plane is drawn (its size on the screen
    // with Size Screen, mitcad#1748: the same transform), in the hover's
    // colour as a hovered face's (setHoverChain), more opaque than the
    // plane's own hover, with an outline twice a highlighted face's: the
    // plane stands out from the other two and from the plane's own tint.
    // In the top layer, which keeps the scene's depth: a body in front
    // hides it as it hides the plane.
    m_planeHoverCue = new AIS_Shape(plane->Shape());
    drawWithoutMeshing(m_planeHoverCue);
    // Over a Plane color of the user's own (mitcad#4680) the hover's colour
    // made readable against it, as a command input's hover is; the plain
    // hover colour over the default fill.
    const QColor cue =
        m_planeColor ? readableHoverColor(m_hoverColor, *m_planeColor, viewColor(ColorRole::Hover, m_backgroundDark))
                     : m_hoverColor;
    const Quantity_Color color = occtColor(cue);
    m_planeHoverCue->SetColor(color);
    m_planeHoverCue->SetMaterial(flatMaterial(0.0f));
    m_planeHoverCue->SetTransparency(kPlaneHoverTransparency);
    const occ::handle<Prs3d_Drawer>& drawer = m_planeHoverCue->Attributes();
    drawer->ShadingAspect()->Aspect()->SetPolygonOffsets(Aspect_POM_Fill, 0.0f, -2.0f);
    drawer->SetFaceBoundaryDraw(true);
    drawer->SetFaceBoundaryAspect(
        new Prs3d_LineAspect(color, Aspect_TOL_SOLID, 2.0 * highlightBoundaryWidth()));
    m_planeHoverCue->SetTransformPersistence(plane->TransformPersistence());
    m_planeHoverCue->SetLocalTransformation(plane->LocalTransformation());
    m_context->Display(m_planeHoverCue, AIS_Shaded, -1, false);
    // An origin plane drawn over the bodies (mitcad#4299): its mark over
    // them too, in the same layer.
    const bool over = std::find(m_originPlanes.begin(), m_originPlanes.end(), plane) != m_originPlanes.end() &&
                      m_originPlanesOver;
    m_context->SetZLayer(m_planeHoverCue, over ? m_originPlaneLayer : Graphic3d_ZLayerId_Top);
  }
  const QString logged = plane.IsNull() ? QStringLiteral("none") : item->logDescription();
  if (logged != m_loggedPlaneHoverCue) {
    m_loggedPlaneHoverCue = logged;
    qDebug().noquote() << QStringLiteral("View plane hover cue: %1").arg(logged);
  }
  // Drawn from the next frame (this may run after paintGL drew one).
  if (!m_view.IsNull()) {
    m_view->Invalidate();
    requestFrame();
  }
}

void OcctViewer::setOriginPlanesOver(bool on) {
  if (on == m_originPlanesOver) {
    return;
  }
  m_originPlanesOver = on;
  // The mark of a hovered plane goes to the planes' layer or back with
  // them: the hover finds the plane under the pointer again.
  if (!m_planeHoverSource.IsNull()) {
    m_context->Remove(m_planeHoverCue, false);
    m_planeHoverCue.Nullify();
    m_planeHoverSource.Nullify();
    m_loggedPlaneHoverCue = QStringLiteral("none");
    qDebug().noquote() << QStringLiteral("View plane hover cue: none");
  }
  for (const occ::handle<AIS_Shape>& plane : m_originPlanes) {
    placeOriginPlane(plane);
  }
  updateReadableHovers(); // the planes' hover back to the input's (mitcad#3180)
  // The hover drawn before belongs to the old layer.
  m_context->ClearDetected(false);
  ResetPreviousMoveTo();
  logOriginPlanesOver();
  sceneChanged();
}

void OcctViewer::logOriginPlanesOver() {
  // The planes drawn in the layer over the bodies, by their uids.
  QString drawn = QStringLiteral("off");
  if (m_originPlanesOver) {
    QStringList planes;
    for (const occ::handle<AIS_Shape>& plane : m_originPlanes) {
      const auto info = m_pickInfo.find(plane.get());
      if (info != m_pickInfo.end() && m_context->IsDisplayed(plane) && plane->ZLayer() == m_originPlaneLayer &&
          !planes.contains(info->second.item.owner)) {
        planes << info->second.item.owner;
      }
    }
    planes.sort();
    drawn = planes.isEmpty() ? QStringLiteral("none") : planes.join(QStringLiteral(", "));
  }
  if (drawn != m_loggedOriginPlanesOver) {
    m_loggedOriginPlanesOver = drawn;
    qDebug().noquote() << QStringLiteral("View origin planes over the bodies: %1").arg(drawn);
  }
}

bool OcctViewer::drawsOriginPlaneOver(const SelectionItem& item) const {
  if (!m_originPlanesOver || item.kind != SelectKind::Plane) {
    return false;
  }
  return std::any_of(m_originPlanes.begin(), m_originPlanes.end(), [this, &item](const occ::handle<AIS_Shape>& plane) {
    const auto info = m_pickInfo.find(plane.get());
    return info != m_pickInfo.end() && info->second.item == item;
  });
}

bool OcctViewer::isOriginPlaneOver(const occ::handle<SelectMgr_EntityOwner>& owner) const {
  if (!m_originPlanesOver || owner.IsNull() || !owner->HasSelectable()) {
    return false;
  }
  const SelectMgr_SelectableObject* source = owner->Selectable().get();
  return std::any_of(m_originPlanes.begin(), m_originPlanes.end(),
                     [source](const occ::handle<AIS_Shape>& plane) { return plane.get() == source; });
}

void OcctViewer::placeOriginPlane(const occ::handle<AIS_Shape>& plane) {
  if (plane.IsNull()) {
    return;
  }
  // Over the bodies with its hover there; back in the default layer with
  // no hover of its own (updateReadableHovers gives it the input's).
  const Graphic3d_ZLayerId layer = m_originPlanesOver ? m_originPlaneLayer : Graphic3d_ZLayerId_Default;
  if (m_originPlanesOver) {
    plane->SetDynamicHilightAttributes(m_originPlaneHover);
  } else if (plane->DynamicHilightAttributes() == m_originPlaneHover) {
    plane->SetDynamicHilightAttributes(occ::handle<Prs3d_Drawer>());
  }
  if (plane->ZLayer() != layer) {
    m_context->SetZLayer(plane, layer);
  }
}

bool OcctViewer::setBrowserDatumHover(const DatumDisplay& datum) {
  if (datum.shape.IsNull() && m_browserDatumHover.shape.IsNull()) {
    return false;
  }
  m_browserDatumHover = datum;
  drawBrowserDatumHover();
  requestFrame();
  return !m_browserDatumStructure.IsNull() && m_browserDatumStructure->IsDisplayed();
}

void OcctViewer::drawBrowserDatumHover() {
  eraseBrowserDatumHover(m_browserDatumStructure);
  const DatumDisplay& datum = m_browserDatumHover;
  if (datum.shape.IsNull()) {
    return;
  }

  // Draw only the datum's own primitive geometry in the Browser's immediate
  // hover layer. The structure has no AIS selection or model triangulation.
  m_browserDatumStructure = new Graphic3d_Structure(m_viewer->StructureManager());
  m_browserDatumStructure->SetInfiniteState(true);
  m_browserDatumStructure->SetZLayer(m_browserHoverLayer);
  if ((m_originOnScreen || datum.keepScreenSize) && datum.screenAnchor) {
    m_browserDatumStructure->SetTransformPersistence(
        new Graphic3d_TransformPers(Graphic3d_TMF_ZoomPers, *datum.screenAnchor));
  }
  const Quantity_Color color = occtColor(m_hoverColor);
  const auto addLines = [&](const occ::handle<Graphic3d_ArrayOfSegments>& lines, double width) {
    const auto group = m_browserDatumStructure->NewGroup();
    group->SetGroupPrimitivesAspect(new Graphic3d_AspectLine3d(color, Aspect_TOL_SOLID, width));
    group->AddPrimitiveArray(lines);
  };

  if (datum.kind == SelectKind::Plane) {
    // The display face is a rectangle. Read its four corners in order,
    // including the corner-style origin and a fitted construction extent.
    std::array<gp_Pnt, 4> corners;
    std::size_t count = 0;
    for (BRepTools_WireExplorer it(BRepTools::OuterWire(TopoDS::Face(datum.shape)));
         it.More() && count < corners.size(); it.Next()) {
      corners[count++] = BRep_Tool::Pnt(it.CurrentVertex());
    }
    if (count != corners.size()) {
      return;
    }
    occ::handle<Graphic3d_ArrayOfTriangles> fill = new Graphic3d_ArrayOfTriangles(4, 6);
    for (const gp_Pnt& corner : corners) {
      fill->AddVertex(corner);
    }
    fill->AddEdges(1, 2, 3);
    fill->AddEdges(1, 3, 4);
    occ::handle<Graphic3d_AspectFillArea3d> aspect = new Graphic3d_AspectFillArea3d();
    aspect->SetInteriorStyle(Aspect_IS_SOLID);
    aspect->SetShadingModel(Graphic3d_TypeOfShadingModel_Unlit);
    aspect->SetFaceCulling(Graphic3d_TypeOfBackfacingModel_DoubleSided);
    aspect->SetInteriorColor(Quantity_ColorRGBA(color, 1.0f - kBrowserHoverThroughTransparency));
    aspect->SetAlphaMode(Graphic3d_AlphaMode_Blend);
    const auto group = m_browserDatumStructure->NewGroup();
    group->SetGroupPrimitivesAspect(aspect);
    group->AddPrimitiveArray(fill);
    occ::handle<Graphic3d_ArrayOfSegments> outline = new Graphic3d_ArrayOfSegments(8);
    for (std::size_t i = 0; i < corners.size(); ++i) {
      outline->AddVertex(corners[i]);
      outline->AddVertex(corners[(i + 1) % corners.size()]);
    }
    addLines(outline, highlightBoundaryWidth());
  } else if (datum.kind == SelectKind::Axis) {
    const BRepAdaptor_Curve axis(TopoDS::Edge(datum.shape));
    occ::handle<Graphic3d_ArrayOfSegments> line = new Graphic3d_ArrayOfSegments(2);
    line->AddVertex(axis.Value(axis.FirstParameter()));
    line->AddVertex(axis.Value(axis.LastParameter()));
    addLines(line, highlightEdgeWidth());
  } else {
    occ::handle<Graphic3d_ArrayOfPoints> point = new Graphic3d_ArrayOfPoints(1);
    point->AddVertex(BRep_Tool::Pnt(TopoDS::Vertex(datum.shape)));
    const auto group = m_browserDatumStructure->NewGroup();
    group->SetGroupPrimitivesAspect(new Graphic3d_AspectMarker3d(Aspect_TOM_BALL, color, 1.5));
    group->AddPrimitiveArray(point);
  }
  m_browserDatumStructure->Display();
}

int OcctViewer::setBrowserHover(const QString& body, const QString& occurrence, bool shown) {
  m_browserHover.shown = shown;
  m_browserHover.body = shown ? body.toStdString() : std::string();
  m_browserHover.occurrence = shown ? occurrence.toStdString() : std::string();
  // Left: a view's revealed body drawn instead (mitcad#5160), not counted
  // as the row's.
  const int drawn = drawBrowserHover();
  return shown ? drawn : 0;
}

QString OcctViewer::hoverRevealName() const {
  QString body = QString::fromStdString(m_hoverReveal.body);
  if (!m_hoverReveal.occurrence.empty()) {
    body += QStringLiteral(" in ") + QString::fromStdString(m_hoverReveal.occurrence);
  }
  return body;
}

const OcctViewer::BrowserHover* OcctViewer::drawnHover() const {
  if (m_browserHover.shown) {
    return &m_browserHover;
  }
  return m_hoverReveal.shown ? &m_hoverReveal : nullptr;
}

std::vector<occ::handle<Graphic3d_Structure>> OcctViewer::browserHoverPresentations(
    std::vector<std::pair<const void*, const void*>>& sources, int* bodies) const {
  std::vector<occ::handle<Graphic3d_Structure>> presentations;
  sources.clear();
  if (bodies != nullptr) {
    *bodies = 0;
  }
  const BrowserHover* hover = drawnHover();
  if (hover == nullptr) {
    return presentations;
  }
  const std::string& occurrence = hover->occurrence;
  const std::string inside = occurrence + "/";
  for (const auto& [key, entry] : m_bodies) {
    // A body row: that body where its occurrence places it; a component's
    // or an occurrence's row: all its bodies, those of the occurrences in
    // it too. The view's revealed body (mitcad#5160) as a body row's.
    const bool wanted = !hover->body.empty()
                            ? entry.uid == hover->body && entry.occurrence == occurrence
                            : entry.occurrence == occurrence || entry.occurrence.rfind(inside, 0) == 0;
    if (!wanted || entry.object.IsNull()) {
      continue;
    }
    // The presentation the view shows of it now (its display mode's): one
    // not computed yet, or to be computed again, is left out, not computed
    // here.
    for (NCollection_Sequence<occ::handle<PrsMgr_Presentation>>::Iterator it(entry.object->Presentations());
         it.More(); it.Next()) {
      const occ::handle<PrsMgr_Presentation>& presentation = it.Value();
      if (presentation.IsNull() || !presentation->IsDisplayed() || presentation->MustBeUpdated()) {
        continue;
      }
      presentations.push_back(presentation);
      sources.emplace_back(presentation.get(), presentation->Transformation().get());
      if (bodies != nullptr) {
        ++*bodies;
      }
      break;
    }
    // Its edges in sight where the view draws them apart (drawsEdgeLayers):
    // the hover's outline of a part hidden inside (mitcad#5232, in Shaded
    // with Visible Edges Only they were the faces' boundaries).
    if (const occ::handle<Graphic3d_Structure> edges = shownPresentation(entry.visibleEdges.get()); !edges.IsNull()) {
      presentations.push_back(edges);
      sources.emplace_back(edges.get(), edges->Transformation().get());
    }
  }
  return presentations;
}

int OcctViewer::drawBrowserHover() {
  for (const occ::handle<Graphic3d_Structure>& shadow : m_browserHoverShadows) {
    shadow->Erase();
  }
  m_browserHoverShadows.clear();
  int bodies = 0;
  const std::vector<occ::handle<Graphic3d_Structure>> presentations =
      browserHoverPresentations(m_browserHoverSources, &bodies);
  // The view's revealed body (mitcad#5160), while no Browser row is
  // hovered and its presentation is drawn: in its own look
  // (drawHoverReveal, mitcad#5425), not in the row's hover colour.
  const BodyEntry* revealed = nullptr;
  if (!m_browserHover.shown && m_hoverReveal.shown && !presentations.empty()) {
    for (const auto& [key, entry] : m_bodies) {
      if (entry.uid == m_hoverReveal.body && entry.occurrence == m_hoverReveal.occurrence && !entry.object.IsNull()) {
        revealed = &entry;
        break;
      }
    }
  }
  if (!presentations.empty() && revealed == nullptr) {
    // The hover's look (setHighlightStyle): in sight as the view's hover
    // draws a whole body; through the others fainter, its face boundaries
    // and edges opaque, so that a part hidden inside shows its outline.
    // Both are immediate layers, which OCCT redraws alone over a copy of
    // the frame without its stencil: the shadows take no part in the body
    // stencil (view/BodyStencil.hpp); the outline through the others shows
    // a hovered body's edges behind a plate at every zoom, on purpose
    // (mitcad#5393).
    const Quantity_Color color = occtColor(m_hoverColor);
    const std::array<Graphic3d_ZLayerId, 2> layers{{Graphic3d_ZLayerId_Top, m_browserHoverLayer}};
    std::array<occ::handle<Prs3d_Drawer>, 2> looks{{new Prs3d_Drawer(), new Prs3d_Drawer()}};
    for (const occ::handle<Prs3d_Drawer>& look : looks) {
      // The line aspects setHighlightStyle widens are its own, copied from
      // the hover's (a drawer without them has none: a null aspect).
      look->SetLink(m_context->HighlightStyle(Prs3d_TypeOfHighlight_Dynamic));
      look->SetOwnLineAspects();
    }
    setHighlightStyle(looks[0], color, kHoverTransparency, highlightEdgeWidth(), highlightBoundaryWidth());
    setHighlightStyle(looks[1], color, kBrowserHoverThroughTransparency, highlightEdgeWidth(),
                      highlightBoundaryWidth());
    const occ::handle<Graphic3d_StructureManager> manager = m_viewer->StructureManager();
    for (const occ::handle<Graphic3d_Structure>& presentation : presentations) {
      for (std::size_t i = 0; i < layers.size(); ++i) {
        // A shadow draws its presentation's own groups (triangles, lines)
        // with its placement: nothing is computed for it.
        occ::handle<Prs3d_PresentationShadow> shadow = new Prs3d_PresentationShadow(manager, presentation);
        shadow->SetZLayer(layers[i]);
        shadow->SetClipPlanes(presentation->ClipPlanes());
        shadow->CStructure()->ViewAffinity = presentation->CStructure()->ViewAffinity;
        shadow->CStructure()->IsForHighlight = 1;
        shadow->Highlight(looks[i], false); // shown with its Display below
        shadow->Display();
        m_browserHoverShadows.push_back(shadow);
      }
    }
  }
  drawHoverReveal(revealed, presentations);
  // A row's shadows are in the immediate layers, drawn over the frame
  // kept; the reveal's veil asked for a full frame (drawHoverReveal).
  requestFrame();
  return bodies;
}

void OcctViewer::drawHoverReveal(const BodyEntry* entry,
                                 const std::vector<occ::handle<Graphic3d_Structure>>& presentations) {
  // The veil lies in the frame OCCT keeps: a full frame when it changes.
  const bool drawn = !m_hoverRevealShadows.empty();
  for (const occ::handle<Graphic3d_Structure>& shadow : m_hoverRevealShadows) {
    shadow->Erase();
  }
  m_hoverRevealShadows.clear();
  if (entry == nullptr) {
    if (!m_hoverRevealEdges.IsNull() && m_context->IsDisplayed(m_hoverRevealEdges)) {
      m_context->Erase(m_hoverRevealEdges, false);
    }
    if (drawn && !m_view.IsNull()) {
      m_view->Invalidate();
    }
    return;
  }
  // The style's faces draw no edges, so the body's presentation has none:
  // its edges are an object of their own, from the same copies of its
  // edges the other styles draw (mitcad#1633; a mesh body's from its mesh),
  // made again only for another body or shape.
  const TopoDS_Shape& source = entry->object->Shape();
  // In sight as the other styles draw a body's edges: Preferences ›
  // Display › Body edge color and width (mitcad#3839).
  const Quantity_Color plainColor = plainEdgeColor(*entry);
  const double plainWidth = plainEdgeWidth(*entry);
  const QString look = QStringLiteral("%1 %2 %3 %4")
                           .arg(plainColor.Red())
                           .arg(plainColor.Green())
                           .arg(plainColor.Blue())
                           .arg(plainWidth);
  bool restyled = false;
  if (m_hoverRevealEdges.IsNull() || !m_hoverRevealSource.IsSame(source)) {
    if (!m_hoverRevealEdges.IsNull()) {
      m_context->Remove(m_hoverRevealEdges, false);
    }
    m_hoverRevealSource = source;
    m_hoverRevealEdges = new AIS_Shape(entry->edges ? entry->edges->drawn() : edgesOf(source));
    drawWithoutMeshing(m_hoverRevealEdges);
    m_hoverRevealLook.clear();
  }
  if (look != m_hoverRevealLook) {
    // Its lines take the aspects when computed: drawn anew below.
    setEdgeStyle(m_hoverRevealEdges, plainColor, plainWidth);
    restyled = !m_hoverRevealLook.isEmpty();
    m_hoverRevealLook = look;
  }
  // Placed and cut (Section Analysis) as the body is.
  m_hoverRevealEdges->SetLocalTransformation(entry->object->Transformation());
  m_hoverRevealEdges->SetClipPlanes(entry->object->ClipPlanes());
  // In sight: against the scene's depth, which holds the body's faces.
  m_context->SetZLayer(m_hoverRevealEdges, m_hoverRevealSightLayer);
  if (!m_context->IsDisplayed(m_hoverRevealEdges)) {
    m_context->Display(m_hoverRevealEdges, AIS_WireFrame, -1, false); // never picked
  }
  if (restyled) {
    m_context->Redisplay(m_hoverRevealEdges, false);
  }
  // Shadows draw their presentation's own groups with its placement and
  // clipping: nothing is computed for them. Highlighted, they take the
  // look's colour (lines) and fill (faces).
  const occ::handle<Graphic3d_StructureManager> manager = m_viewer->StructureManager();
  const auto addShadow = [this, &manager](const occ::handle<Graphic3d_Structure>& presentation,
                                          Graphic3d_ZLayerId layer, const occ::handle<Prs3d_Drawer>& look) {
    occ::handle<Prs3d_PresentationShadow> shadow = new Prs3d_PresentationShadow(manager, presentation);
    shadow->SetZLayer(layer);
    shadow->SetClipPlanes(presentation->ClipPlanes());
    shadow->CStructure()->ViewAffinity = presentation->CStructure()->ViewAffinity;
    shadow->CStructure()->IsForHighlight = 1;
    shadow->Highlight(look, false); // shown with its Display below
    shadow->Display();
    m_hoverRevealShadows.push_back(shadow);
  };
  const auto lookOf = [this](const Quantity_Color& color, float transparency) {
    // The line aspects setHighlightStyle widens are its own, copied from
    // the hover's (a drawer without them has none: a null aspect).
    occ::handle<Prs3d_Drawer> look = new Prs3d_Drawer();
    look->SetLink(m_context->HighlightStyle(Prs3d_TypeOfHighlight_Dynamic));
    look->SetOwnLineAspects();
    setHighlightStyle(look, color, transparency, highlightEdgeWidth(), highlightBoundaryWidth());
    return look;
  };
  // The veil: the body's faces in its own colour, faint, through
  // everything, in the hidden-edge layer (no depth test, the frame OCCT
  // keeps): its faces look fainter, and where another body hides it, it
  // shows through. Under the immediate layers, so that its edges, the
  // face's own hover and the selection lie over it unchanged. The body's
  // own presentation stays as it is: picked as before.
  constexpr float kVeilTransparency = 0.75f; // as a Browser row's hover through the others
  Quantity_Color own = kBodyColor;
  if (entry->object->HasColor()) {
    entry->object->Color(own);
  }
  const occ::handle<Prs3d_Drawer> veil = lookOf(own, kVeilTransparency);
  for (const occ::handle<Graphic3d_Structure>& presentation : presentations) {
    addShadow(presentation, m_hiddenLayer, veil);
  }
  // Behind its faces: the same edges' presentation again, without depth,
  // in a colour apart from the faces, the hover's tint and the edges in
  // sight (HoverHiddenEdge, docs/ui-conventions.md), solid. The edges in
  // sight cover it where nothing hides them; no hidden lines computed.
  for (NCollection_Sequence<occ::handle<PrsMgr_Presentation>>::Iterator it(m_hoverRevealEdges->Presentations());
       it.More(); it.Next()) {
    const occ::handle<PrsMgr_Presentation>& presentation = it.Value();
    if (presentation.IsNull() || !presentation->IsDisplayed() || presentation->MustBeUpdated()) {
      continue;
    }
    addShadow(presentation, m_hoverRevealHiddenLayer, lookOf(viewRole(ColorRole::HoverHiddenEdge), 0.0f));
    break;
  }
  // For the UI tests (mitcad#5425): the look drawn, when it changes.
  const QString logged = QStringLiteral("View hover reveal look: faces %1 with a veil at %2%, edges behind "
                                        "faces %3, edges in sight %4 %5 px")
                             .arg(qtColor(own).name())
                             .arg(qRound((1.0f - kVeilTransparency) * 100.0f))
                             .arg(viewColor(ColorRole::HoverHiddenEdge, false).name())
                             .arg(qtColor(plainColor).name())
                             .arg(plainWidth, 0, 'g', 3);
  if (logged != m_loggedHoverRevealLook) {
    m_loggedHoverRevealLook = logged;
    qDebug().noquote() << logged;
  }
  if (!m_view.IsNull()) {
    m_view->Invalidate();
  }
}

void OcctViewer::updateHoverReveal() {
  BrowserHover wanted;
  if (m_visualStyle == VisualStyle::ShadedHiddenEdgesOnHover && !m_renderedMode && !m_sketchEditing &&
      !m_sketchInput && !m_pointerOutside && !m_hoveredOwner.IsNull() && !hoverHeldBack()) {
    // A face, edge or vertex of a body or the whole body (the Bodies
    // filter): the body, where its occurrence places it.
    const auto info =
        m_pickInfo.find(dynamic_cast<const AIS_InteractiveObject*>(m_hoveredOwner->Selectable().get()));
    if (info != m_pickInfo.end() && info->second.body && !info->second.item.owner.isEmpty()) {
      wanted.shown = true;
      wanted.body = info->second.item.owner.toStdString();
      wanted.occurrence = info->second.item.occurrence.toStdString();
    }
  }
  if (wanted.shown == m_hoverReveal.shown && wanted.body == m_hoverReveal.body &&
      wanted.occurrence == m_hoverReveal.occurrence) {
    return;
  }
  m_hoverReveal = wanted;
  if (wanted.shown) {
    qDebug().noquote() << QStringLiteral("View hover reveal: %1 shown").arg(hoverRevealName());
  } else {
    qDebug().noquote() << QStringLiteral("View hover reveal: hidden");
  }
  // A Browser row's hover stays as it is; the body shows when it ends.
  if (!m_browserHover.shown) {
    drawBrowserHover();
  }
}

occ::handle<Prs3d_Drawer> OcctViewer::hoverThroughStyle(const occ::handle<Prs3d_Drawer>& style) const {
  // The hover's look where bodies hide the item (mitcad#4237, the pick
  // list's hovered row), as the Browser's hover draws a row's bodies
  // through the others (drawBrowserHover): in the style's colour, faces
  // fainter, their boundaries, edges and vertices opaque, in that hover's
  // layer without a depth test, which writes no depth and holds nothing
  // that can be picked. The line aspects setHighlightStyle widens are its
  // own, copied from the style's.
  occ::handle<Prs3d_Drawer> look = new Prs3d_Drawer();
  look->SetLink(style);
  look->SetOwnLineAspects();
  setHighlightStyle(look, style->Color(), kBrowserHoverThroughTransparency, highlightEdgeWidth(),
                    highlightBoundaryWidth());
  look->SetZLayer(m_browserHoverLayer);
  return look;
}

void OcctViewer::refreshBrowserHover() {
  if (drawnHover() == nullptr) {
    return;
  }
  std::vector<std::pair<const void*, const void*>> sources;
  browserHoverPresentations(sources);
  if (sources != m_browserHoverSources) {
    drawBrowserHover();
  }
}

namespace {

// Whether the owner is its object's whole-shape owner (selection mode 0),
// not one of its faces, edges or vertices (modes of their own). Mode 0 has
// a single owner for the whole shape, shared by all its sensitive
// entities.
bool wholeShapeOwner(const occ::handle<SelectMgr_EntityOwner>& owner) {
  if (!owner->HasSelectable()) {
    return false;
  }
  const occ::handle<SelectMgr_Selection>& selection = owner->Selectable()->Selection(0);
  if (selection.IsNull() || selection->Entities().IsEmpty()) {
    return false;
  }
  const occ::handle<SelectMgr_SensitiveEntity>& entity = selection->Entities().First();
  return !entity.IsNull() && !entity->BaseSensitive().IsNull() && entity->BaseSensitive()->OwnerId() == owner;
}

} // namespace

const SelectionItem* OcctViewer::editedSketchPickItem(const occ::handle<SelectMgr_EntityOwner>& owner) const {
  if (m_throughSketch.isEmpty() || m_sketchesBehind || m_profilesFirst || owner.IsNull()) {
    return nullptr;
  }
  const auto info = m_pickInfo.find(dynamic_cast<const AIS_InteractiveObject*>(owner->Selectable().get()));
  return info != m_pickInfo.end() ? &info->second.item : nullptr;
}

std::optional<SelectionItem>
OcctViewer::itemFor(const occ::handle<SelectMgr_EntityOwner>& owner) const {
  if (owner.IsNull()) {
    return std::nullopt;
  }
  // Each owner of a window's pick named once (mitcad#5721).
  if (m_windowNames != nullptr) {
    if (const auto known = m_windowNames->find(owner.get()); known != m_windowNames->end()) {
      return known->second;
    }
    std::optional<SelectionItem> item = nameOwner(owner);
    m_windowNames->emplace(owner.get(), item);
    return item;
  }
  return nameOwner(owner);
}

std::optional<SelectKind> OcctViewer::ownerKind(const occ::handle<SelectMgr_EntityOwner>& owner) const {
  if (owner.IsNull()) {
    return std::nullopt;
  }
  const auto info = m_pickInfo.find(dynamic_cast<const AIS_InteractiveObject*>(owner->Selectable().get()));
  if (info == m_pickInfo.end()) {
    return std::nullopt;
  }
  if (!info->second.body) {
    return info->second.item.kind;
  }
  // As nameOwner tells a body's parts from the body.
  const occ::handle<StdSelect_BRepOwner> brep = occ::handle<StdSelect_BRepOwner>::DownCast(owner);
  if (brep.IsNull() || !brep->HasShape() || wholeShapeOwner(owner)) {
    return info->second.item.kind;
  }
  switch (brep->Shape().ShapeType()) {
  case TopAbs_FACE:
    return SelectKind::Face;
  case TopAbs_EDGE:
    return SelectKind::Edge;
  case TopAbs_VERTEX:
    return SelectKind::Vertex;
  default:
    return info->second.item.kind;
  }
}

std::optional<SelectionItem>
OcctViewer::nameOwner(const occ::handle<SelectMgr_EntityOwner>& owner) const {
  if (owner.IsNull()) {
    return std::nullopt;
  }
  const auto info = m_pickInfo.find(
      dynamic_cast<const AIS_InteractiveObject*>(owner->Selectable().get()));
  if (info == m_pickInfo.end()) {
    return std::nullopt;
  }
  if (!info->second.body) {
    return info->second.item;
  }
  // A face, edge or vertex of a body is named through the body's shape; a
  // pick of the whole body is the body.
  const geometry::Shape& body = *info->second.body;
  SelectionItem item = info->second.item;
  const occ::handle<StdSelect_BRepOwner> brep = occ::handle<StdSelect_BRepOwner>::DownCast(owner);
  if (brep.IsNull() || !brep->HasShape()) {
    return item;
  }
  // A body whose shape is a lone face (a single sewn strip or face,
  // mitcad#2544), edge or vertex: its whole-body owner has that face's
  // shape too, and is still the body.
  if (wholeShapeOwner(owner)) {
    return item;
  }
  const TopoDS_Shape& part = brep->Shape();
  // An edge's curve type, found once while the object is shown (PickInfo).
  const auto curveTypeOf = [&info](const TopoDS_Shape& edge) {
    const void* const key = edge.TShape().get();
    const auto known = info->second.curveTypes.find(key);
    return known != info->second.curveTypes.end()
               ? known->second
               : info->second.curveTypes.emplace(key, curveType(edge)).first->second;
  };
  switch (part.ShapeType()) {
  case TopAbs_FACE: {
    const geometry::NameList& names = body.names_of_face(part);
    if (names.empty()) {
      return std::nullopt; // cannot be referred to
    }
    item.kind = SelectKind::Face;
    item.name = QString::fromStdString(names.front());
    item.geometry = surfaceType(part);
    return item;
  }
  case TopAbs_EDGE: {
    const auto name = body.name_of_edge(part);
    if (!name) {
      // A free edge of a surface body has no name: with no command and
      // while an input takes openings, it is picked as a single free edge,
      // by its opening and its middle (mitcad#1927, #1955), with its
      // curve's type, so that an axis takes a straight one (mitcad#2889).
      if (m_openingEdges) {
        const int index = body.edge_index(part);
        if (const auto opening = openingOfEdge(body, index)) {
          SelectionItem free = freeEdgeItem(item.owner, *opening, edgeMiddle(body, index), item.occurrence);
          free.geometry = curveTypeOf(part);
          return free;
        }
      }
      return std::nullopt;
    }
    item.kind = SelectKind::Edge;
    item.name = QString::fromStdString(*name);
    item.geometry = curveTypeOf(part);
    return item;
  }
  case TopAbs_VERTEX: {
    const auto name = body.name_of_vertex(part);
    if (!name) {
      return std::nullopt;
    }
    item.kind = SelectKind::Vertex;
    item.name = QString::fromStdString(*name);
    item.geometry = QStringLiteral("point");
    return item;
  }
  default:
    return item;
  }
}

std::optional<std::array<double, 3>>
OcctViewer::pickedPoint(const occ::handle<SelectMgr_EntityOwner>& owner) const {
  const occ::handle<StdSelect_ViewerSelector3d>& selector = m_context->MainSelector();
  for (int rank = 1; rank <= selector->NbPicked(); ++rank) {
    if (selector->Picked(rank) != owner) {
      continue;
    }
    gp_Pnt point = pickedPointOf(rank);
    // In the component's coordinates when an occurrence places the body.
    if (owner->HasSelectable() && owner->Selectable()->HasTransformation()) {
      gp_Trsf inverse = owner->Selectable()->Transformation();
      inverse.Invert();
      point.Transform(inverse);
    }
    return std::array<double, 3>{point.X(), point.Y(), point.Z()};
  }
  return std::nullopt;
}

occ::handle<SelectMgr_EntityOwner> OcctViewer::detectQuietly(const NCollection_Vec2<int>& pixel) {
  const occ::handle<StdSelect_ViewerSelector3d>& selector = m_context->MainSelector();
  // refusedPickPoints()'s two searches (mitcad#5772): the first one's
  // owners under each pixel, in the selector's order, kept; the second,
  // without the input's test, tries them again instead of picking. Only
  // then: a tested owner may look at the selector's other owners
  // (accepts()) and an edge's sight at where the pick hit it.
  std::vector<occ::handle<SelectMgr_EntityOwner>>* recorded = nullptr;
  const std::vector<occ::handle<SelectMgr_EntityOwner>>* ranked = nullptr;
  if (m_pixelOwners != nullptr) {
    const auto [there, fresh] = m_pixelOwners->try_emplace(std::make_pair(pixel.x(), pixel.y()));
    if (fresh) {
      recorded = &there->second;
    } else if (m_untestedPicks) {
      ranked = &there->second;
    }
  }
  if (ranked == nullptr) {
    const PickWork before = pickWork(m_context);
    QElapsedTimer selectorClock;
    selectorClock.start();
    selector->Pick(pixel.x(), pixel.y(), m_view);
    if (m_searchCost != nullptr) {
      m_searchCost->selectorNs += selectorClock.nsecsElapsed();
      const PickWork after = pickWork(m_context);
      m_searchCost->trees += static_cast<int>(after.trees - before.trees);
      m_searchCost->treesNs += after.treesNs - before.treesNs;
      m_searchCost->orderingNs += after.orderingNs - before.orderingNs;
      m_searchCost->mostUnderPixel = std::max(m_searchCost->mostUnderPixel, selector->NbPicked());
    }
    if (recorded != nullptr) {
      for (int rank = 1; rank <= selector->NbPicked(); ++rank) {
        recorded->push_back(selector->Picked(rank));
      }
    }
  } else if (m_searchCost != nullptr) {
    ++m_searchCost->sharedPicks;
  }
  const occ::handle<SelectMgr_AndOrFilter>& filters = m_context->GlobalFilter();
  const int count = ranked != nullptr ? static_cast<int>(ranked->size()) : selector->NbPicked();
  for (int rank = 1; rank <= count; ++rank) {
    const occ::handle<SelectMgr_EntityOwner>& owner =
        ranked != nullptr ? (*ranked)[static_cast<std::size_t>(rank - 1)] : selector->Picked(rank);
    if (!owner.IsNull() && (filters.IsNull() || filters->IsOk(owner))) {
      return owner;
    }
    if (m_context->PickingStrategy() == SelectMgr_PickingStrategy_OnlyTopmost) {
      break;
    }
  }
  return occ::handle<SelectMgr_EntityOwner>();
}

// What accepts() said of each owner under the pixel being decided
// (m_pixelAccepts, mitcad#5772): set for one pixel's pick and tests.
struct OcctViewer::PixelAccepts {
  const OcctViewer* viewer;
  std::map<const SelectMgr_EntityOwner*, bool>* before;
  std::map<const SelectMgr_EntityOwner*, bool> said;
  explicit PixelAccepts(const OcctViewer* of) : viewer(of), before(of->m_pixelAccepts) {
    viewer->m_pixelAccepts = &said;
  }
  ~PixelAccepts() { viewer->m_pixelAccepts = before; }
  PixelAccepts(const PixelAccepts&) = delete;
  PixelAccepts& operator=(const PixelAccepts&) = delete;
};

bool OcctViewer::pickPointsReady() const {
  return !m_pointerInputPending && !isNavigating() && PressedMouseButtons() == Aspect_VKeyMouse_NONE;
}

std::vector<std::pair<SelectionItem, QPoint>> OcctViewer::pickPoints(SelectFilter kinds, const PlaceWanted& wanted) {
  std::vector<std::pair<SelectionItem, QPoint>> found;
  // Candidate probes use the command's model-backed filter too. Respect
  // the same worker ownership boundary as hover and actual clicks.
  if (!pickPointsReady() || m_pickingSuspended || m_view->Window().IsNull()) {
    m_pickPointsCost = PickPointsCost();
    return found;
  }
  // What the search costs, for the UI tests' logs (mitcad#5736).
  PickPointsCost cost;
  QElapsedTimer searchClock;
  searchClock.start();
  qint64 picksNs = 0;
  qint64 testsNs = 0;
  // Whether a place is looked for at all: an item not wanted is neither
  // tested nor tried at its points.
  const auto isWanted = [&wanted, &cost](const SelectionItem& item) {
    ++cost.items;
    if (wanted && !wanted(item)) {
      return false;
    }
    ++cost.wanted;
    return true;
  };
  // Each owner's test once while the points are tried (accepts()); a
  // nested call keeps the outer one's.
  std::map<const SelectMgr_EntityOwner*, std::pair<OwnerTest, SelectKind>> ownerTests;
  const bool outer = m_ownerTests == nullptr;
  if (outer) {
    m_ownerTests = &ownerTests;
  }
  struct OwnerTestsEnd {
    OcctViewer* viewer;
    bool outer;
    ~OwnerTestsEnd() {
      if (outer) {
        viewer->m_ownerTests = nullptr;
      }
    }
  } ownerTestsEnd{this, outer};
  // The selector's picks and the edges' sight tests add to this search's
  // cost (mitcad#5772); a nested search's to its own.
  struct SearchCostScope {
    const OcctViewer* viewer;
    OcctViewer::PickPointsCost* before;
    ~SearchCostScope() { viewer->m_searchCost = before; }
  } searchCostScope{this, m_searchCost};
  m_searchCost = &cost;
  // A point well inside a face: the centre of the circle inscribed in its
  // fattest triangle (the largest such circle), as far from that
  // triangle's sides as any point of it. The middle of the largest
  // triangle can lie at an edge of the face where the triangulation has
  // long thin triangles (planes through Delabella, mitcad#644), where a
  // click a pixel off picks the face beside it.
  const auto middleOf = [](const TopoDS_Face& face) -> std::optional<gp_Pnt> {
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation> mesh = BRep_Tool::Triangulation(face, location);
    if (mesh.IsNull()) {
      return std::nullopt;
    }
    double largest = -1.0;
    gp_Pnt middle;
    for (int t = 1; t <= mesh->NbTriangles(); ++t) {
      int a = 0;
      int b = 0;
      int c = 0;
      mesh->Triangle(t).Get(a, b, c);
      const gp_Pnt pa = mesh->Node(a);
      const gp_Pnt pb = mesh->Node(b);
      const gp_Pnt pc = mesh->Node(c);
      // Each corner weighted by the length of the side across it.
      const double acrossA = pb.Distance(pc);
      const double acrossB = pc.Distance(pa);
      const double acrossC = pa.Distance(pb);
      const double perimeter = acrossA + acrossB + acrossC;
      if (perimeter <= 0.0) {
        continue;
      }
      // Twice the area over the perimeter: the inscribed circle's radius.
      const double inscribed = gp_Vec(pa, pb).Crossed(gp_Vec(pa, pc)).Magnitude() / perimeter;
      if (inscribed > largest) {
        largest = inscribed;
        middle = gp_Pnt((acrossA * pa.XYZ() + acrossB * pb.XYZ() + acrossC * pc.XYZ()) / perimeter);
      }
    }
    if (largest <= 0.0) {
      return std::nullopt;
    }
    return middle.Transformed(location.Transformation());
  };
  // The middles of `count` triangles spread over a face's triangulation,
  // leaving out those `front` says turn away from the eye (mitcad#2062).
  const auto middlesOf = [](const TopoDS_Face& face, int count, const std::vector<bool>* front) {
    std::vector<gp_Pnt> middles;
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation> mesh = BRep_Tool::Triangulation(face, location);
    if (mesh.IsNull() || mesh->NbTriangles() == 0 || count <= 0) {
      return middles;
    }
    const int triangles = mesh->NbTriangles();
    for (int k = 0; k < std::min(count, triangles); ++k) {
      const int t = 1 + static_cast<int>(static_cast<long long>(k) * triangles / std::min(count, triangles));
      if (front != nullptr && static_cast<std::size_t>(t - 1) < front->size() &&
          !(*front)[static_cast<std::size_t>(t - 1)]) {
        continue;
      }
      int a = 0;
      int b = 0;
      int c = 0;
      mesh->Triangle(t).Get(a, b, c);
      const gp_Pnt middle((mesh->Node(a).XYZ() + mesh->Node(b).XYZ() + mesh->Node(c).XYZ()) / 3.0);
      middles.push_back(middle.Transformed(location.Transformation()));
    }
    return middles;
  };
  // The point at the middle of a face's parameter range, when it is on the
  // face.
  const auto parameterMiddleOf = [](const TopoDS_Face& face) -> std::optional<gp_Pnt> {
    TopLoc_Location location;
    if (BRep_Tool::Surface(face, location).IsNull()) {
      return std::nullopt; // a mesh body's face has no parameters
    }
    double u1 = 0.0;
    double u2 = 0.0;
    double v1 = 0.0;
    double v2 = 0.0;
    BRepTools::UVBounds(face, u1, u2, v1, v2);
    const gp_Pnt2d uv((u1 + u2) / 2.0, (v1 + v2) / 2.0);
    if (BRepClass_FaceClassifier(face, uv, Precision::Confusion()).State() != TopAbs_IN) {
      return std::nullopt;
    }
    return BRepAdaptor_Surface(face).Value(uv.X(), uv.Y());
  };
  const QRect inside = rect().adjusted(4, 4, -4, -4);
  if (kinds.testFlag(SelectKind::Profile)) {
    for (const auto& [key, profile] : m_profiles) {
      // (A structured binding cannot be captured before C++20.)
      const std::pair<std::string, std::string>& named = key;
      if (wanted) {
        const auto info = m_pickInfo.find(profile.get());
        SelectionItem item;
        if (info != m_pickInfo.end()) {
          item = info->second.item;
        } else {
          item.kind = SelectKind::Profile;
          item.owner = QString::fromStdString(named.first);
          item.name = QString::fromStdString(named.second);
        }
        if (!isWanted(item)) {
          continue;
        }
      }
      // Whether a click at the point picks this profile.
      const auto picksProfile = [&](const QPointF& at) -> std::optional<SelectionItem> {
        if (!inside.contains(at.toPoint()) || isCovered(at)) {
          return std::nullopt;
        }
        const PixelAccepts pixel(this);
        const occ::handle<SelectMgr_EntityOwner> owner = detectQuietly(toDevicePixels(at));
        auto item = itemFor(owner);
        if (item && item->kind == SelectKind::Profile && item->owner.toStdString() == named.first &&
            item->name.toStdString() == named.second && accepts(owner)) {
          return item;
        }
        return std::nullopt;
      };
      bool placed = false;
      for (TopExp_Explorer faces(profile->Shape(), TopAbs_FACE); faces.More() && !placed; faces.Next()) {
        const TopoDS_Face& face = TopoDS::Face(faces.Current());
        const auto middle = middleOf(face);
        if (!middle) {
          continue;
        }
        const QPointF at = toWidgetF(*middle);
        if (const auto item = picksProfile(at)) {
          found.emplace_back(*item, at.toPoint());
          placed = true;
        }
      }
      // Its middle under a handle, which keeps a click there (mitcad#1105):
      // another place of it, whose neighbours pick it too.
      for (TopExp_Explorer faces(profile->Shape(), TopAbs_FACE); faces.More() && !placed; faces.Next()) {
        for (const gp_Pnt& point : middlesOf(TopoDS::Face(faces.Current()), 24, nullptr)) {
          const QPointF at = QPointF(toWidgetF(point).toPoint());
          const auto item = picksProfile(at);
          if (item && picksProfile(at + QPointF(2, 0)) && picksProfile(at + QPointF(-2, 0)) &&
              picksProfile(at + QPointF(0, 2)) && picksProfile(at + QPointF(0, -2))) {
            found.emplace_back(*item, at.toPoint());
            placed = true;
            break;
          }
        }
      }
    }
  }
  struct PickBody {
    std::shared_ptr<geometry::Shape> shape;
    gp_Trsf placement;
    std::optional<SelectionItem> body; // its owner and occurrence, as a pick names them
    bool shown = false;                // the body as the view shows it, not a selection's overlay
  };
  const auto bodyItem = [this](const AIS_InteractiveObject* object) -> std::optional<SelectionItem> {
    const auto info = m_pickInfo.find(object);
    return info == m_pickInfo.end() ? std::nullopt : std::optional<SelectionItem>(info->second.item);
  };
  std::vector<PickBody> sources;
  for (const auto& [key, entry] : m_bodies) {
    (void)key;
    if (entry.style == BodyDisplay::Style::Normal && entry.shape) {
      sources.push_back({entry.shape, entry.placement.Transformation(), bodyItem(entry.object.get()), true});
    }
  }
  // Also log points on selected source topology after a preview replaced
  // the body. The actual selector below still decides which are pickable.
  for (const auto& highlight : m_highlights) {
    const auto info = m_pickInfo.find(highlight.get());
    if (info == m_pickInfo.end() || !info->second.body) { continue; }
    const gp_Trsf placement = highlight->Transformation();
    if (std::none_of(sources.begin(), sources.end(), [&](const PickBody& source) {
          return source.shape == info->second.body && sameTransformation(source.placement, placement);
        })) {
      sources.push_back({info->second.body, placement, info->second.item, false});
    }
  }
  // Whether the filter and the input's test take an item at all, wherever
  // it is clicked (accepts() without the pick's own conditions): an item
  // they refuse is not tried at its points (mitcad#697).
  const auto mayTake = [this](const SelectionItem& item) {
    if (!activeKinds().testFlag(item.kind) || unselectable(item)) {
      return false;
    }
    if (!m_pickTest || m_untestedPicks) {
      return true;
    }
    PickCase how;
    how.expanded = m_scoped && (m_shiftHeld || m_contextPick);
    if (item.kind != SelectKind::Edge) {
      return m_pickTest(item, how);
    }
    // An edge in sight or behind a face: either may be taken.
    for (const EdgeSight sight : {EdgeSight::Visible, EdgeSight::Occluded}) {
      how.sight = [sight] { return sight; };
      if (m_pickTest(item, how)) {
        return true;
      }
    }
    return false;
  };
  // What a click at each pixel tried picks, the item when accepted: the
  // points of a part small in the view (a toothed part's hundreds of faces,
  // edges and vertices, each face tried at up to 26 points) fall on the
  // same pixels again and again, and each try is a pick in the view.
  std::map<std::pair<int, int>, std::optional<SelectionItem>> picked;
  // The pixels are tried without MoveTo's highlight (detectQuietly()):
  // each new face MoveTo detected built and drew its highlight, most of a
  // list's 30-70 s on a large design (mitcad#2062); with that and the
  // faces turned away left out, a list takes a small fraction of that.
  const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
  const PickEye eye{camera->Eye(), camera->Direction(), !camera->IsOrthographic()};
  const bool culling =
      m_sectionClip.IsNull() && (m_view->ClipPlanes().IsNull() || m_view->ClipPlanes()->IsEmpty());
  // What a click at the logical pixel picks and the input takes; none off
  // the view or under a card over it.
  const auto pickPixel = [&](const QPoint& at) -> const std::optional<SelectionItem>* {
    if (!inside.contains(at) || isCovered(at)) {
      return nullptr;
    }
    auto there = picked.find({at.x(), at.y()});
    if (there == picked.end()) {
      QElapsedTimer pickClock;
      pickClock.start();
      std::optional<SelectionItem> item;
      {
        // The filter's test of each owner in turn and the pick place's of
        // the one taken: once each at this pixel (m_pixelAccepts).
        const PixelAccepts pixel(this);
        const occ::handle<SelectMgr_EntityOwner> owner = detectQuietly(toDevicePixels(at));
        item = itemFor(owner);
        if (item && !accepts(owner)) {
          item.reset();
        }
      }
      there = picked.emplace(std::make_pair(at.x(), at.y()), std::move(item)).first;
      ++cost.picks;
      picksNs += pickClock.nsecsElapsed();
    } else {
      ++cost.pixelsAgain;
    }
    return &there->second;
  };
  for (const PickBody& source : sources) {
    const geometry::Shape& body = *source.shape;
    const gp_Trsf& placement = source.placement;
    // What a click at the point picks and the input takes, and where.
    const auto pickAt = [&](const gp_Pnt& local) -> std::pair<const std::optional<SelectionItem>*, QPoint> {
      // Probe the exact logical pixel that callers receive (the projection
      // rounded to the nearest pixel), including its device pixels at 2x.
      const QPoint at = toWidgetF(local.Transformed(placement)).toPoint();
      return {pickPixel(at), at};
    };
    // Whether a click at the point picks the named item.
    const auto probe = [&](const gp_Pnt& local, SelectKind kind, const std::string& name) {
      const auto [item, at] = pickAt(local);
      if (item != nullptr && *item && (*item)->kind == kind && (*item)->name.toStdString() == name) {
        found.emplace_back(**item, at);
        return true;
      }
      return false;
    };
    // Whether the filter and the input's test take an item, timed.
    const auto tested = [&](const SelectionItem& item) {
      QElapsedTimer testClock;
      testClock.start();
      const bool taken = mayTake(item);
      testsNs += testClock.nsecsElapsed();
      cost.taken += taken ? 1 : 0;
      return taken;
    };
    // The whole body, where a click on one of its faces picks it: one
    // place, also for a body that is a lone face (mitcad#2544).
    if (kinds.testFlag(SelectKind::Body) && source.body && source.body->kind == SelectKind::Body &&
        isWanted(*source.body) && tested(*source.body)) {
      const auto picksBody = [&source](const std::optional<SelectionItem>* item) {
        return item != nullptr && *item && (*item)->kind == SelectKind::Body && **item == *source.body;
      };
      const auto probeBody = [&](const gp_Pnt& local) {
        const auto [item, at] = pickAt(local);
        if (picksBody(item)) {
          found.emplace_back(**item, at);
          return true;
        }
        return false;
      };
      bool placed = false;
      for (int i = 0; i < body.face_count() && !placed; ++i) {
        const TopoDS_Face& face = body.face(i);
        const auto middle = parameterMiddleOf(face);
        placed = middle && probeBody(*middle);
        if (!placed) {
          const auto fattest = middleOf(face);
          placed = fattest && probeBody(*fattest);
        }
      }
      // No face's middle picks it (mitcad#3507): a cube most of which lies
      // inside a cylinder of the same occurrence has its faces' middles
      // inside the cylinder, hidden, or at the cylinder's outline, where
      // the cylinder takes a click within its pick width; the part of a
      // face that shows was never tried. Points spread over the faces'
      // triangles that turn towards the eye (view/PickSpread.hpp): the
      // first whose neighbours 2 pixels away pick the body too, clear of
      // another body's outline; else the first that picks it. At most
      // kBodySpreadPoints points, so that a hidden body of many faces
      // costs a bounded number of picks.
      if (!placed) {
        constexpr int kBodySpreadPoints = 96;
        PickFacing facing;
        if (source.shown && culling) {
          facing = pickFacing(body.occt(), placement, eye);
        }
        const auto clear = [&](const QPoint& at) {
          const QPoint steps[] = {QPoint(2, 0), QPoint(-2, 0), QPoint(0, 2), QPoint(0, -2)};
          return std::all_of(std::begin(steps), std::end(steps),
                             [&](const QPoint& step) { return picksBody(pickPixel(at + step)); });
        };
        std::optional<std::pair<SelectionItem, QPoint>> first;
        int tried = 0;
        for (int i = 0; i < body.face_count() && !placed && tried < kBodySpreadPoints; ++i) {
          const std::vector<bool>* front = facing.Seek(body.face(i));
          for (const gp_Pnt& point : pickSpread(body.face(i), 24, front)) {
            if (tried++ >= kBodySpreadPoints) {
              break;
            }
            const auto [item, at] = pickAt(point);
            if (!picksBody(item)) {
              continue;
            }
            if (clear(at)) {
              found.emplace_back(**item, at);
              placed = true;
              break;
            }
            if (!first) {
              first.emplace(**item, at);
            }
          }
        }
        if (!placed && first) {
          found.push_back(*first);
        }
      }
    }
    // Whether a click could take the body's named face, edge or vertex,
    // when a place for it is wanted; its geometry's type (`geometryOf()`)
    // is worked out only then.
    const auto takes = [&source, &isWanted, &tested](SelectKind kind, const std::string& name,
                                                     const auto& geometryOf) {
      if (!source.body) {
        return true; // tried at its points (and what they pick wanted at the end)
      }
      SelectionItem item = *source.body;
      item.kind = kind;
      item.name = QString::fromStdString(name);
      if (!isWanted(item)) {
        return false;
      }
      item.geometry = geometryOf();
      return tested(item);
    };
    if (kinds.testFlag(SelectKind::Face)) {
      // Which of the shown body's triangles turn away from the eye on a
      // closed shell (view/PickFacing.hpp): a click there picks the
      // shell's near side, so they are not tried, nor a face that has no
      // other. About half a solid's faces and fallback points (mitcad#2062).
      // Not where a section shows the insides, nor on a selection's
      // overlay, which a preview may have bared. Made for the body's first
      // face that is tried (mitcad#5736: none of a body whose faces are
      // not wanted).
      PickFacing facing;
      bool facingMade = false;
      for (int i = 0; i < body.face_count(); ++i) {
        if (body.face_names(i).empty() || !takes(SelectKind::Face, body.face_names(i).front(), [&body, i] {
              return surfaceType(body.face(i));
            })) {
          continue;
        }
        if (!facingMade) {
          facingMade = true;
          if (source.shown && culling) {
            facing = pickFacing(body.occt(), placement, eye);
          }
        }
        const std::vector<bool>* front = facing.Seek(body.face(i));
        if (front != nullptr && std::none_of(front->begin(), front->end(), [](bool towards) { return towards; })) {
          continue; // wholly on the far side of its solid
        }
        // The middle of the face's parameters first: across a narrow face
        // (a fillet's strip) the middle, where neither edge beside it is
        // nearer (mitcad#29).
        const TopoDS_Face& face = body.face(i);
        if (const auto middle = parameterMiddleOf(face);
            middle && probe(*middle, SelectKind::Face, body.face_names(i).front())) {
          continue;
        }
        if (const auto middle = middleOf(face);
            middle && probe(*middle, SelectKind::Face, body.face_names(i).front())) {
          continue;
        }
        // Where those are hidden or covered (a curved face's far side, a
        // preview in front of it, mitcad#656): the middles of its next
        // largest triangles.
        bool middlePicks = false;
        for (const gp_Pnt& middle : middlesOf(face, 24, front)) {
          if (probe(middle, SelectKind::Face, body.face_names(i).front())) {
            middlePicks = true;
            break;
          }
        }
        // Where the origin planes drawn over the bodies cover those
        // (setOriginPlanesOver, mitcad#4299: a click there takes a plane):
        // points spread over its triangles, nearer their corners, which
        // reach the part of the face beside the planes' squares.
        if (!middlePicks && m_originPlanesOver) {
          for (const gp_Pnt& point : pickSpread(face, 24, front)) {
            if (probe(point, SelectKind::Face, body.face_names(i).front())) {
              break;
            }
          }
        }
      }
    }
    if (kinds.testFlag(SelectKind::Edge)) {
      for (int i = 0; i < body.edge_count(); ++i) {
        // A free edge, which has no name, by its opening and its middle
        // with no command and while an input takes openings (mitcad#1927,
        // #1955), as itemFor names it, with its curve's type (mitcad#2889).
        std::string name = body.edge_name(i);
        if (name.empty() && m_openingEdges) {
          if (const auto opening = openingOfEdge(body, i)) {
            name = freeEdgeItem(QString(), *opening, edgeMiddle(body, i)).name.toStdString();
          }
        }
        if (!takes(SelectKind::Edge, name, [&body, i] { return curveType(body.edge(i)); })) {
          continue;
        }
        const BRepAdaptor_Curve curve(body.edge(i));
        // The middle first; where it is hidden or covered (a circle's far
        // side, under a card at the top of the view), its quarters
        // (mitcad#656: a shaft's top edge).
        for (const double at : {0.5, 0.75, 0.25}) {
          if (probe(curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * at),
                    SelectKind::Edge, name)) {
            break;
          }
        }
      }
    }
    if (kinds.testFlag(SelectKind::Vertex)) {
      for (int i = 0; i < body.vertex_count(); ++i) {
        if (takes(SelectKind::Vertex, body.vertex_name(i), [] { return QStringLiteral("point"); })) {
          probe(BRep_Tool::Pnt(body.vertex(i)), SelectKind::Vertex, body.vertex_name(i));
        }
      }
    }
  }
  // The probes changed nothing drawn (detectQuietly), but the context's
  // detection (the hover's owner, its place in the main selector's picks)
  // no longer matches the selector: cleared. Its highlight goes with it,
  // which only a frame shows; without a detection the frame drew the same
  // scene again (mitcad#5877: a frame of a large assembly is a quarter of a
  // second, and a UI test's step searched up to three times).
  const bool detected = m_context->HasDetected();
  m_context->ClearDetected(false);
  if (detected) {
    sceneChanged();
  }
  // What an item of no known body picked (tried at its points) only when
  // wanted.
  if (wanted) {
    const auto unwanted = [&wanted](const std::pair<SelectionItem, QPoint>& place) { return !wanted(place.first); };
    found.erase(std::remove_if(found.begin(), found.end(), unwanted), found.end());
  }
  cost.totalMs = searchClock.elapsed();
  cost.picksMs = picksNs / 1000000;
  cost.testsMs = testsNs / 1000000;
  cost.selectorMs = cost.selectorNs / 1000000;
  cost.treesMs = cost.treesNs / 1000000;
  cost.orderingMs = cost.orderingNs / 1000000;
  cost.sightMs = cost.sightNs / 1000000;
  m_pickPointsCost = cost;
  // For the UI tests' slow steps (mitcad#5766): a driver step over 1 s
  // names the searches it ran and the costliest one's counts, whichever
  // caller searched, so the check's table shows for every UI test whether
  // a slow step is the search of every item shown.
  QStringList searched;
  const std::pair<SelectKind, const char*> kindWords[] = {{SelectKind::Face, "faces"},
                                                         {SelectKind::Edge, "edges"},
                                                         {SelectKind::Vertex, "vertices"},
                                                         {SelectKind::Profile, "profiles"},
                                                         {SelectKind::Body, "bodies"}};
  for (const auto& [kind, word] : kindWords) {
    if (kinds.testFlag(kind)) {
      searched << QLatin1String(word);
    }
  }
  const QString counts =
      QStringLiteral("%1 of %2: %3 items, %4 wanted, %5 taken, %6 found; %7 view picks in %8 ms")
          .arg(searched.join(QStringLiteral(", ")),
               wanted ? QStringLiteral("only those asked for") : QStringLiteral("all shown"))
          .arg(cost.items)
          .arg(cost.wanted)
          .arg(cost.taken)
          .arg(static_cast<qulonglong>(found.size()))
          .arg(cost.picks)
          .arg(cost.picksMs);
  // What the view picks were made of (mitcad#5772).
  const QString viewPicks = PickSearchNotes::viewPicks({cost.selectorMs, cost.trees, cost.treesMs, cost.orderingMs,
                                                        cost.mostUnderPixel, cost.sightTests, cost.sightMs,
                                                        cost.sharedPicks});
  PickSearchNotes::add(cost.totalMs, counts + viewPicks +
                                         QStringLiteral(", %1 pixels again, item tests %2 ms")
                                             .arg(cost.pixelsAgain)
                                             .arg(cost.testsMs));
  return found;
}

bool OcctViewer::accepts(const occ::handle<SelectMgr_EntityOwner>& owner) const {
  if (owner.IsNull()) {
    return false;
  }
  // While pickPoints() decides a pixel (mitcad#5772): each owner under it
  // once, whoever asks (the filter, the pick place, a face's look at the
  // edges under the pixel); the pixel, the view and the input stand still.
  if (m_pixelAccepts != nullptr) {
    if (const auto known = m_pixelAccepts->find(owner.get()); known != m_pixelAccepts->end()) {
      return known->second;
    }
    // The record is the pixel's; a test that runs a search of its own
    // sets and restores its own.
    std::map<const SelectMgr_EntityOwner*, bool>* const said = m_pixelAccepts;
    const bool taken = acceptsOwner(owner);
    said->emplace(owner.get(), taken);
    return taken;
  }
  return acceptsOwner(owner);
}

EdgeSight OcctViewer::countedEdgeSight(const occ::handle<SelectMgr_EntityOwner>& owner) const {
  if (m_searchCost == nullptr) {
    return edgeSight(owner);
  }
  QElapsedTimer sightClock;
  sightClock.start();
  const EdgeSight sight = edgeSight(owner);
  ++m_searchCost->sightTests;
  m_searchCost->sightNs += sightClock.nsecsElapsed();
  return sight;
}

bool OcctViewer::acceptsOwner(const occ::handle<SelectMgr_EntityOwner>& owner) const {
  if (owner.IsNull()) {
    return false;
  }
  if (owner->Selectable() == m_orientationCube) {
    return true;
  }
  // MoveTo also runs from paintGL in a model job's nested event loop.
  // In particular, command predicates can query bodyShape() and must not
  // reach the document while the worker owns it.
  if (m_pickingSuspended) {
    m_hoverMissed = true; // looked for again at the job's end
    return false;
  }
  // A window that keeps one kind (mitcad#5721): each owner of a kind the
  // view picks goes into OCCT's selection untested; OnSelectionChanged tests
  // and names them kind by kind (windowItemsOfOneKind).
  if (m_windowKindsDeferred) {
    const std::optional<SelectKind> kind = ownerKind(owner);
    return kind && activeKinds().testFlag(*kind);
  }
  // The owner's own test: kept while pickPoints() tries its points, unless
  // it asked which part of an edge the pick hit, which differs by point.
  const auto tested = [this, &owner]() -> std::pair<OwnerTest, SelectKind> {
    if (m_ownerTests != nullptr) {
      if (const auto known = m_ownerTests->find(owner.get()); known != m_ownerTests->end()) {
        return known->second;
      }
    }
    bool sightAsked = false;
    const auto test = [&]() -> std::pair<OwnerTest, SelectKind> {
      const auto item = itemFor(owner);
      // A body or a sketch whose Selectable is off (mitcad#3244): never
      // taken, whatever the filter, Shift or the finer test say, also not
      // as what a click refused (untestedClickItem).
      if (!item || !activeKinds().testFlag(item->kind) || unselectable(*item)) {
        return {OwnerTest::Refused, SelectKind::Body};
      }
      if (!m_pickTest || m_untestedPicks) {
        return {OwnerTest::Accepted, item->kind};
      }
      PickCase how;
      how.window = m_windowSelecting;
      how.expanded = m_scoped && (m_shiftHeld || m_contextPick) && !m_windowSelecting;
      if (item->kind == SelectKind::Edge) {
        how.sight = [this, &owner, &sightAsked] {
          sightAsked = true;
          return countedEdgeSight(owner);
        };
      }
      return {m_pickTest(*item, how) ? OwnerTest::Tested : OwnerTest::Refused, item->kind};
    };
    const std::pair<OwnerTest, SelectKind> result = test();
    if (m_ownerTests != nullptr && !sightAsked) {
      m_ownerTests->emplace(owner.get(), result);
    }
    return result;
  };
  const auto [verdict, kind] = tested();
  if (verdict != OwnerTest::Tested) {
    return verdict == OwnerTest::Accepted;
  }
  // Create Sketch's plane behind a face the pick refuses (mitcad#3231):
  // not taken there, so that the hover marks neither and a click gives the
  // face's refusal, as MainWindow::onPicked's check of a click does. An
  // origin plane drawn over the bodies is taken where it is drawn
  // (mitcad#4299).
  if (kind == SelectKind::Plane && m_planePickCue && !m_windowSelecting && !isOriginPlaneOver(owner) &&
      refusedFaceBefore(owner)) {
    return false;
  }
  const bool area = kind == SelectKind::Face || kind == SelectKind::Plane || kind == SelectKind::Body;
  if (m_scoped && !m_windowSelecting && area) {
    // A click within an edge's reach that the scope lets it take picks the
    // edge, also one behind the face or the plane (mitcad#217: occluded
    // edges offered, or reached with Shift, which also offers the sketch's
    // own plane in front of them); faces, planes and bodies are areas, an
    // edge a precise target.
    const occ::handle<StdSelect_ViewerSelector3d>& selector = m_context->MainSelector();
    for (int rank = 1; rank <= selector->NbPicked(); ++rank) {
      const occ::handle<SelectMgr_EntityOwner> other = selector->Picked(rank);
      const occ::handle<StdSelect_BRepOwner> brep = occ::handle<StdSelect_BRepOwner>::DownCast(other);
      if (brep.IsNull() || !brep->HasShape() || brep->Shape().ShapeType() != TopAbs_EDGE) {
        continue;
      }
      const std::optional<SelectionItem> edge = itemFor(other);
      if (edge && edge->kind == SelectKind::Edge && accepts(other)) {
        return false;
      }
    }
  }
  return true;
}

bool OcctViewer::refusedFaceBefore(const occ::handle<SelectMgr_EntityOwner>& plane) const {
  if (!m_pickTest) {
    return false;
  }
  // The pick's order as OCCT sorted it (planes behind the model while the
  // pick lasts, setPlanesBehind): what lies under the pointer before the
  // plane, the orientation cube left out as untestedClickItem() does.
  const occ::handle<StdSelect_ViewerSelector3d>& selector = m_context->MainSelector();
  for (int rank = 1; rank <= selector->NbPicked(); ++rank) {
    const occ::handle<SelectMgr_EntityOwner> other = selector->Picked(rank);
    if (other == plane) {
      return false;
    }
    if (other.IsNull() || other->Selectable() == m_orientationCube) {
      continue;
    }
    const std::optional<SelectionItem> item = itemFor(other);
    if (!item || !activeKinds().testFlag(item->kind)) {
      continue;
    }
    // The first of the filter's kinds decides: a plane in front, or a face
    // the pick takes (which the hover and the click take instead), lets the
    // plane be.
    return item->kind == SelectKind::Face && !m_pickTest(*item, PickCase());
  }
  return false;
}

const Bnd_Box& OcctViewer::placedBox(const BodyEntry& entry) const {
  if (!entry.occluder) {
    entry.occluder = std::make_shared<Occluder>();
    if (entry.shape) {
      entry.occluder->placed = entry.shape->occt().Moved(entry.placement);
      // From the shown body's mesh, with room for the faces between its
      // nodes.
      Bnd_Box& box = entry.occluder->box;
      BRepBndLib::Add(entry.occluder->placed, box, true);
      if (!box.IsVoid()) {
        box.Enlarge(kOcclusionTolerance + 0.01 * std::sqrt(box.SquareExtent()));
      }
    }
  }
  return entry.occluder->box;
}

namespace {

// Where a box lies against a window of the view (decideWindowByBounds).
enum class WindowSide { Inside, Outside, Crossing };

} // namespace

void OcctViewer::decideWindowByBounds() {
  restoreWindowDecided();
  if (!m_windowSelecting || m_pickingSuspended || activeKinds() != SelectFilter(SelectKind::Body) ||
      m_view->Window().IsNull()) {
    return;
  }
  const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
  const bool perspective = !camera->IsOrthographic();
  const gp_Pnt eye = camera->Eye();
  const gp_Dir sight = camera->Direction();
  const QRectF area = m_windowRect;
  // The box's corners in the widget: all inside the window, or their own
  // rectangle apart from it. A corner behind the eye (a perspective view)
  // leaves the box to OCCT.
  const auto side = [&](const Bnd_Box& box) {
    if (box.IsVoid() || box.IsOpen()) {
      return WindowSide::Crossing;
    }
    double x1 = 0.0;
    double y1 = 0.0;
    double z1 = 0.0;
    double x2 = 0.0;
    double y2 = 0.0;
    double z2 = 0.0;
    box.Get(x1, y1, z1, x2, y2, z2);
    bool allInside = true;
    double left = std::numeric_limits<double>::infinity();
    double right = -std::numeric_limits<double>::infinity();
    double top = std::numeric_limits<double>::infinity();
    double bottom = -std::numeric_limits<double>::infinity();
    for (int corner = 0; corner < 8; ++corner) {
      const gp_Pnt point((corner & 1) != 0 ? x2 : x1, (corner & 2) != 0 ? y2 : y1, (corner & 4) != 0 ? z2 : z1);
      if (perspective && gp_Vec(eye, point).Dot(gp_Vec(sight)) <= 0.0) {
        return WindowSide::Crossing;
      }
      const QPointF at = toWidgetF(point);
      if (!std::isfinite(at.x()) || !std::isfinite(at.y())) {
        return WindowSide::Crossing;
      }
      allInside = allInside && area.contains(at);
      left = std::min(left, at.x());
      right = std::max(right, at.x());
      top = std::min(top, at.y());
      bottom = std::max(bottom, at.y());
    }
    if (allInside) {
      return WindowSide::Inside;
    }
    const bool apart =
        right < area.left() || left > area.right() || bottom < area.top() || top > area.bottom();
    return apart ? WindowSide::Outside : WindowSide::Crossing;
  };
  int inside = 0;
  int outside = 0;
  int crossing = 0;
  const auto decide = [&](const occ::handle<AIS_Shape>& object, const Bnd_Box& box) {
    if (!m_context->IsDisplayed(object)) {
      return; // OCCT picks nothing of it either
    }
    const WindowSide where = side(box);
    if (where == WindowSide::Crossing) {
      ++crossing;
      return;
    }
    if (where == WindowSide::Inside) {
      // The owner of the whole body (selection mode 0), as OCCT would have
      // reported it; the filter decides it as it decides OCCT's.
      const occ::handle<SelectMgr_Selection>& selection = object->Selection(0);
      if (selection.IsNull() || selection->Entities().IsEmpty()) {
        ++crossing;
        return;
      }
      const occ::handle<SelectMgr_EntityOwner> owner =
          selection->Entities().First()->BaseSensitive()->OwnerId();
      if (owner.IsNull()) {
        ++crossing;
        return;
      }
      m_windowInside.push_back(owner);
      ++inside;
    } else {
      ++outside;
    }
    m_context->Deactivate(object);
    m_windowDecided.push_back(object);
  };
  // The bodies picked as bodies (activatePicking: selection mode 0).
  for (const auto& [key, entry] : m_bodies) {
    const auto info = entry.object.IsNull() ? m_pickInfo.end() : m_pickInfo.find(entry.object.get());
    if (info == m_pickInfo.end() || !info->second.body) {
      continue;
    }
    // One the view does not pick (mitcad#3244, its occurrence's too,
    // mitcad#3292) is never taken: left out of OCCT's pick as one outside
    // the window, its box not tried.
    if (unselectable(info->second.item)) {
      if (m_context->IsDisplayed(entry.object)) {
        ++outside;
        m_context->Deactivate(entry.object);
        m_windowDecided.push_back(entry.object);
      }
      continue;
    }
    decide(entry.object, placedBox(entry));
  }
  // The selected bodies' highlights, which stay pickable over them (not
  // over a ghost, activatePicking).
  for (const occ::handle<AIS_Shape>& highlight : m_highlights) {
    const auto info = m_pickInfo.find(highlight.get());
    if (info == m_pickInfo.end() || info->second.body || info->second.item.kind != SelectKind::Body ||
        isGhosted(info->second.item.occurrence) || highlight->Shape().IsNull()) {
      continue;
    }
    Bnd_Box box;
    const TopoDS_Shape placed = highlight->HasTransformation()
                                    ? highlight->Shape().Moved(TopLoc_Location(highlight->LocalTransformation()))
                                    : highlight->Shape();
    BRepBndLib::Add(placed, box, false);
    if (!box.IsVoid()) {
      box.Enlarge(kOcclusionTolerance + 0.01 * std::sqrt(box.SquareExtent()));
    }
    decide(highlight, box);
  }
  qDebug().noquote() << QStringLiteral("Window pick by bounds: %1 inside, %2 outside, %3 crossing")
                            .arg(inside)
                            .arg(outside)
                            .arg(crossing);
}

void OcctViewer::restoreWindowDecided() {
  const std::vector<occ::handle<AIS_Shape>> decided = std::move(m_windowDecided);
  m_windowDecided.clear();
  m_windowInside.clear();
  for (const occ::handle<AIS_Shape>& object : decided) {
    activatePicking(object);
  }
}

bool OcctViewer::occluded(const gp_Pnt& point) const {
  const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
  // From the point towards the eye: along the view in an orthographic
  // view, to the eye in a perspective one.
  gp_Dir toEye = camera->Direction().Reversed();
  double reach = 1.0e9;
  if (!camera->IsOrthographic()) {
    const gp_Vec towards(point, camera->Eye());
    reach = towards.Magnitude();
    if (reach <= kOcclusionTolerance) {
      return false;
    }
    toEye = gp_Dir(towards);
  }
  const gp_Lin ray(point, toEye);
  for (const auto& [key, entry] : m_bodies) {
    // Bodies drawn see-through (previews, ghosts, inactive components'
    // ghosts, transparent bodies, mitcad#1093, faded ones, mitcad#3236) hide
    // nothing, nor do the bodies of the Translucent style (mitcad#3256);
    // hidden bodies are not shown at all.
    if (entry.style != BodyDisplay::Style::Normal || entry.inactive || entry.transparent || entry.fade > 0.0 ||
        drawnTranslucent(entry) || !entry.shape) {
      continue;
    }
    placedBox(entry);
    Occluder& occluder = *entry.occluder;
    if (occluder.box.IsVoid() || occluder.box.IsOut(ray)) {
      continue;
    }
    // Any face of the body that the line meets between the point and the
    // eye hides it, as the body's nearest intersection did; only the faces
    // whose boxes the line passes can (mitcad#5772). A face's box holds the
    // face: a plane's its edges' curves, another face's its surface over
    // the face's parameters, each with its tolerances, and room for the
    // tolerance a hit on its boundary may have.
    if (!occluder.facesListed) {
      occluder.facesListed = true;
      for (TopExp_Explorer explorer(occluder.placed, TopAbs_FACE); explorer.More(); explorer.Next()) {
        Occluder::Face face;
        face.face = TopoDS::Face(explorer.Current());
        BRepBndLib::Add(face.face, face.box, false);
        if (!face.box.IsVoid()) {
          face.box.Enlarge(kOcclusionTolerance + BRep_Tool::MaxTolerance(face.face, TopAbs_VERTEX));
        }
        occluder.faces.push_back(std::move(face));
      }
    }
    for (Occluder::Face& face : occluder.faces) {
      if (!face.box.IsVoid() && face.box.IsOut(ray)) {
        continue;
      }
      if (face.intersector.IsNull()) {
        face.intersector = new IntCurvesFace_Intersector(face.face, Precision::Confusion());
      }
      face.intersector->Perform(ray, kOcclusionTolerance, reach);
      if (face.intersector->IsDone() && face.intersector->NbPnt() > 0) {
        return true;
      }
    }
  }
  return false;
}

std::vector<OcctViewer::ViewHit>
OcctViewer::pickAt(double x, double y, bool first,
                   const std::function<bool(const std::string& uid, const std::string& occurrence)>& accept) const {
  std::vector<ViewHit> hits;
  if (m_view.IsNull() || !std::isfinite(x) || !std::isfinite(y)) {
    return hits;
  }
  // The line of sight through the point: the view's normalized coordinates
  // are OCCT's projection space (x and y from -1 to 1), its near and far
  // planes at z -1 and 1.
  const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
  const gp_Pnt nearPoint = camera->UnProject(gp_Pnt(x, y, -1.0));
  const gp_Pnt farPoint = camera->UnProject(gp_Pnt(x, y, 1.0));
  const gp_Vec along(nearPoint, farPoint);
  if (!(along.Magnitude() > Precision::Confusion())) {
    return hits;
  }
  // A perspective view shows what lies in front of its eye; an orthographic
  // one everything along the line (a long finite reach, as occluded()'s).
  const bool perspective = !camera->IsOrthographic();
  const gp_Lin line(perspective ? camera->Eye() : nearPoint, gp_Dir(along));
  constexpr double kReach = 1.0e9;
  const double from = perspective ? 0.0 : -kReach;
  const gp_Vec viewDirection(camera->Direction());
  for (const auto& [key, entry] : m_bodies) {
    // The bodies bodiesBox takes: shown as placed, not previews or ghosts.
    if (entry.object.IsNull() || entry.ghosted || entry.style != BodyDisplay::Style::Normal || !entry.shape ||
        !m_context->IsDisplayed(entry.object)) {
      continue;
    }
    if (accept && !accept(entry.uid, entry.occurrence)) {
      continue;
    }
    placedBox(entry);
    Occluder& occluder = *entry.occluder;
    if (occluder.box.IsVoid() || occluder.box.IsOut(line)) {
      continue;
    }
    if (!occluder.intersector) {
      occluder.intersector = std::make_unique<IntCurvesFace_ShapeIntersector>();
      occluder.intersector->Load(occluder.placed, Precision::Confusion());
    }
    occluder.intersector->Perform(line, from, kReach);
    if (!occluder.intersector->IsDone() || occluder.intersector->NbPnt() == 0) {
      continue;
    }
    Bnd_Box bounds;
    BRepBndLib::AddOptimal(occluder.placed, bounds, true, false);
    for (int i = 1; i <= occluder.intersector->NbPnt(); ++i) {
      ViewHit hit;
      hit.point = occluder.intersector->Pnt(i);
      // The face's normal out of the material (its orientation kept).
      gp_Pnt on;
      gp_Vec normal;
      BRepGProp_Face(occluder.intersector->Face(i))
          .Normal(occluder.intersector->UParameter(i), occluder.intersector->VParameter(i), on, normal);
      hit.normal = normal.Magnitude() > gp::Resolution() ? gp_Dir(normal) : gp_Dir(viewDirection.Reversed());
      hit.uid = entry.uid;
      hit.occurrence = entry.occurrence;
      hit.bounds = bounds;
      hit.distance = gp_Vec(camera->Eye(), hit.point).Dot(viewDirection);
      hits.push_back(hit);
    }
  }
  std::stable_sort(hits.begin(), hits.end(),
                   [](const ViewHit& a, const ViewHit& b) { return a.distance < b.distance; });
  if (first && hits.size() > 1) {
    hits.resize(1);
  }
  return hits;
}

Bnd_Box OcctViewer::shownBounds(int* count) const {
  Bnd_Box box;
  int bodies = 0;
  for (const auto& [key, entry] : m_bodies) {
    if (entry.object.IsNull() || entry.ghosted || entry.style != BodyDisplay::Style::Normal ||
        !m_context->IsDisplayed(entry.object)) {
      continue;
    }
    // Exact for planar faces (their mesh's corners), without tolerances.
    Bnd_Box placed;
    BRepBndLib::AddOptimal(entry.object->Shape().Moved(entry.placement), placed, true, false);
    if (!placed.IsVoid()) {
      box.Add(placed);
      ++bodies;
    }
  }
  if (count != nullptr) {
    *count = bodies;
  }
  return box;
}

EdgeSight OcctViewer::edgeSight(const occ::handle<SelectMgr_EntityOwner>& owner) const {
  const occ::handle<StdSelect_BRepOwner> brep = occ::handle<StdSelect_BRepOwner>::DownCast(owner);
  if (brep.IsNull() || !brep->HasShape()) {
    return EdgeSight::Visible;
  }
  // A body's edge, or a selection's highlight: a compound of the edges.
  std::vector<TopoDS_Edge> edges;
  for (TopExp_Explorer explorer(brep->Shape(), TopAbs_EDGE); explorer.More(); explorer.Next()) {
    edges.push_back(TopoDS::Edge(explorer.Current()));
  }
  if (edges.empty()) {
    return EdgeSight::Visible;
  }
  // A placed body's edges are in its component's coordinates.
  gp_Trsf toWorld;
  if (owner->HasSelectable() && owner->Selectable()->HasTransformation()) {
    toWorld = owner->Selectable()->Transformation();
  }
  if (m_windowSelecting) {
    bool visible = false;
    bool hidden = false;
    for (const TopoDS_Edge& edge : edges) {
      const EdgeSight sight = windowSight(edge, toWorld);
      visible = visible || sight != EdgeSight::Occluded;
      hidden = hidden || sight != EdgeSight::Visible;
    }
    return visible && hidden ? EdgeSight::Both : hidden ? EdgeSight::Occluded : EdgeSight::Visible;
  }
  // A click: the point of the edges nearest where it hit.
  const std::optional<gp_Pnt> picked = pickedWorldPoint(owner);
  std::optional<gp_Pnt> nearest;
  double nearestDistance = 0.0;
  for (const TopoDS_Edge& edge : edges) {
    const BRepAdaptor_Curve curve(edge);
    gp_Pnt onEdge = curve.Value((curve.FirstParameter() + curve.LastParameter()) / 2.0);
    if (picked) {
      const gp_Pnt local = picked->Transformed(toWorld.Inverted());
      double parameter = 0.0;
      ShapeAnalysis_Curve().Project(curve, local, Precision::Confusion(), onEdge, parameter);
    }
    const double distance = picked ? onEdge.Distance(picked->Transformed(toWorld.Inverted())) : 0.0;
    if (!nearest || distance < nearestDistance) {
      nearest = onEdge;
      nearestDistance = distance;
    }
  }
  return occluded(nearest->Transformed(toWorld)) ? EdgeSight::Occluded : EdgeSight::Visible;
}

EdgeSight OcctViewer::windowSight(const TopoDS_Edge& edge, const gp_Trsf& toWorld) const {
  // The part of the edge inside the window: its samples there.
  const BRepAdaptor_Curve curve(edge);
  const double first = curve.FirstParameter();
  const double last = curve.LastParameter();
  bool visible = false;
  bool hidden = false;
  for (int i = 1; i < kSightSamples && !(visible && hidden); ++i) {
    const gp_Pnt point =
        curve.Value(first + (last - first) * double(i) / double(kSightSamples)).Transformed(toWorld);
    if (!m_windowRect.contains(toWidgetF(point))) {
      continue;
    }
    (occluded(point) ? hidden : visible) = true;
  }
  if (!visible && !hidden) {
    // A short edge the window crosses between the samples: its middle.
    return occluded(curve.Value((first + last) / 2.0).Transformed(toWorld)) ? EdgeSight::Occluded
                                                                            : EdgeSight::Visible;
  }
  return visible && hidden ? EdgeSight::Both : hidden ? EdgeSight::Occluded : EdgeSight::Visible;
}

std::vector<OcctViewer::EdgePlace> OcctViewer::edgePlaces() {
  std::vector<EdgePlace> found;
  if (m_view->Window().IsNull()) {
    return found;
  }
  const QRect inside = rect().adjusted(4, 4, -4, -4);
  const occ::handle<StdSelect_ViewerSelector3d>& selector = m_context->MainSelector();
  constexpr int kSamples = 16;
  for (const auto& [key, entry] : m_bodies) {
    if (entry.style != BodyDisplay::Style::Normal || !entry.shape) {
      continue;
    }
    const geometry::Shape& body = *entry.shape;
    const gp_Trsf placement = entry.placement.Transformation();
    for (int i = 0; i < body.edge_count(); ++i) {
      const TopoDS_Edge& edge = body.edge(i);
      const BRepAdaptor_Curve curve(edge);
      const double first = curve.FirstParameter();
      const double last = curve.LastParameter();
      // Per part (in sight, behind faces): the place nearest the edge's
      // middle, and how far from it.
      std::array<std::optional<std::pair<QPoint, int>>, 2> best;
      for (int k = 1; k < kSamples; ++k) {
        const double parameter = first + (last - first) * double(k) / double(kSamples);
        const gp_Pnt world = curve.Value(parameter).Transformed(placement);
        const QPointF at = toWidgetF(world);
        if (!inside.contains(at.toPoint()) || isCovered(at)) {
          continue;
        }
        const std::size_t side = occluded(world) ? std::size_t{1} : std::size_t{0};
        const int distance = std::abs(k - kSamples / 2);
        if (best[side] && best[side]->second <= distance) {
          continue;
        }
        // The edge is what a click there hits first, filters aside, and no
        // other edge is within reach there.
        const NCollection_Vec2<int> pixel = toDevicePixels(at);
        selector->Pick(pixel.x(), pixel.y(), m_view);
        bool clean = selector->NbPicked() >= 1;
        for (int rank = 1; clean && rank <= selector->NbPicked(); ++rank) {
          const occ::handle<StdSelect_BRepOwner> hit =
              occ::handle<StdSelect_BRepOwner>::DownCast(selector->Picked(rank));
          const bool ours = !hit.IsNull() && hit->Selectable().get() == entry.object.get() && hit->HasShape() &&
                            hit->Shape().IsSame(edge);
          if (rank == 1) {
            clean = ours;
          } else if (!ours && !hit.IsNull() && hit->HasShape() && hit->Shape().ShapeType() == TopAbs_EDGE) {
            clean = false;
          }
        }
        if (!clean) {
          continue;
        }
        best[side] = std::make_pair(at.toPoint(), distance);
      }
      for (std::size_t side = 0; side < best.size(); ++side) {
        if (!best[side]) {
          continue;
        }
        EdgePlace place;
        place.item = {SelectKind::Edge, QString::fromStdString(entry.uid),
                      QString::fromStdString(body.edge_name(i)), curveType(edge),
                      QString::fromStdString(entry.occurrence)};
        place.at = best[side]->first;
        place.sight = side == 0 ? EdgeSight::Visible : EdgeSight::Occluded;
        found.push_back(place);
      }
    }
  }
  m_context->ClearDetected(false);
  sceneChanged();
  return found;
}

void OcctViewer::OnSelectionChanged(const occ::handle<AIS_InteractiveContext>& context,
                                    const occ::handle<V3d_View>& view) {
  AIS_ViewController::OnSelectionChanged(context, view);
  if (m_cubeClick) {
    m_cubeClick = false;
    m_context->ClearSelected(false);
    restoreWindowDecided();
    return;
  }
  Selection items;
  std::size_t windowOwners = 0; // what a window held (mitcad#5721)
  // The filter tests in full from here on (accepts).
  const bool oneKind = m_windowKindsDeferred;
  m_windowKindsDeferred = false;
  if (oneKind) {
    items = windowItemsOfOneKind(windowOwners);
  } else {
    // Each item once, by a set (mitcad#1631: a window over a large design
    // holds tens of thousands of edges and faces).
    QSet<SelectionItem> taken;
    for (m_context->InitSelected(); m_context->MoreSelected(); m_context->NextSelected()) {
      ++windowOwners;
      if (auto item = itemFor(m_context->SelectedOwner())) {
        if (!m_windowPick) {
          item->at = pickedPoint(m_context->SelectedOwner());
        }
        if (!taken.contains(*item)) {
          taken.insert(*item);
          items.append(*item);
        }
      }
    }
    // The bodies the window held by their boxes (decideWindowByBounds), as
    // OCCT's pick would have taken them: through the view's filter.
    if (m_windowPick) {
      for (const occ::handle<SelectMgr_EntityOwner>& owner : m_windowInside) {
        ++windowOwners;
        if (!accepts(owner)) {
          continue;
        }
        if (const auto item = itemFor(owner); item && !taken.contains(*item)) {
          taken.insert(*item);
          items.append(*item);
        }
      }
    }
  }
  m_context->ClearSelected(false);
  if (m_windowPick && m_windowNames != nullptr) {
    // How much of what the window held was named (mitcad#5721): a window
    // over a dense corner holds every face, edge and vertex there, and one
    // that keeps one kind names only the owners of the kinds it tried.
    qDebug().noquote() << QStringLiteral("Window pick named: %1 of %2 owner(s), %3 item(s)%4")
                              .arg(m_windowNames->size())
                              .arg(windowOwners)
                              .arg(items.size())
                              .arg(oneKind ? QStringLiteral(", one kind") : QString());
  }
  restoreWindowDecided();
  // A click that took the active component's item before a nearer one of
  // another component (mitcad#420).
  if (!m_windowPick && items.size() == 1 && mitcad::pickPrioritized(m_context) && !outsideActive(items.first())) {
    qDebug().noquote() << QStringLiteral("Pick priority: active %1").arg(m_activeScope.name);
  }
  // A click that took a sketch region before a nearer face, body or plane
  // (mitcad#1222: a region inside a body).
  if (!m_windowPick && items.size() == 1 && items.first().kind == SelectKind::Profile &&
      mitcad::pickMovedAhead(m_context)) {
    qDebug().noquote() << QStringLiteral("Pick priority: profile %1/%2 before a nearer face")
                              .arg(items.first().owner, items.first().name);
  }
  // A click that took an origin plane drawn over the bodies before a
  // nearer item (mitcad#4299: a plane inside a body).
  if (!m_windowPick && items.size() == 1 && drawsOriginPlaneOver(items.first()) &&
      mitcad::pickMovedAhead(m_context)) {
    qDebug().noquote()
        << QStringLiteral("Pick priority: origin plane %1 before a nearer item").arg(items.first().owner);
  }
  // A click in sketch mode that took the edited sketch's curve or point
  // before a nearer item (mitcad#2729: a boss's top edge over a curve of
  // the face's outline).
  if (!m_windowPick && items.size() == 1 &&
      (items.first().kind == SelectKind::SketchCurve || items.first().kind == SelectKind::SketchPoint) &&
      mitcad::pickSketchFirst(m_context)) {
    qDebug().noquote() << QStringLiteral("Pick priority: sketch %1 %2/%3 before a nearer item")
                              .arg(items.first().kind == SelectKind::SketchCurve ? QStringLiteral("curve")
                                                                                 : QStringLiteral("point"),
                                   items.first().owner, items.first().name);
  }
  // A click that took a region of the Sketch's sketch before another
  // sketch's region under it (mitcad#5378).
  if (!m_windowPick && items.size() == 1 && items.first().kind == SelectKind::Profile &&
      items.first().owner == m_profilesOfFirst && mitcad::pickSketchFirst(m_context)) {
    qDebug().noquote() << QStringLiteral("Pick priority: profile %1/%2 before another sketch's")
                              .arg(items.first().owner, items.first().name);
  }
  m_context->MainSelector()->AllowOverlapDetection(false);
  m_windowSelecting = false; // what follows is a hover or a click again
  m_clickPickedNothing = !m_windowPick && items.isEmpty();
  if (m_windowPick && m_windowClock.isValid()) {
    // The view's own part of a window selection (mitcad#670): from the
    // release to the selection OCCT reports.
    qDebug().noquote() << QStringLiteral("Timing window pick: %1 ms, %2 item(s)")
                              .arg(static_cast<double>(m_windowClock.nsecsElapsed()) / 1.0e6, 0, 'f', 2)
                              .arg(items.size());
  }
  // Where the click was, before what it picked (mitcad#1196); both with the
  // click's number (mitcad#1713).
  const quint64 click = m_windowPick ? 0 : ++m_clickSerial;
  if (click != 0 && m_clickDoubleClick) {
    m_doubleClickSerial = click;
  }
  if (!m_windowPick && !isCovered(m_clickPosition)) {
    emit clickedAt(m_clickPosition, m_pressModifiers, click, items);
  }
  // A click that picked nothing because a job holds picking (a preview
  // computed, mitcad#3827: the edge clicked was lost without a word): its
  // pick once the job has ended (takeSuspendedClick), with this number.
  if (!m_windowPick && items.isEmpty() && m_pickingSuspended && m_keepsBusyClicks && !isCovered(m_clickPosition)) {
    const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
    m_suspendedClick =
        SuspendedClick{m_clickPosition, m_pressModifiers, click, camera->Eye(), camera->Center(), camera->Scale(), size()};
    qDebug().noquote() << QStringLiteral("Click while the model computes: taken once it is done");
    return;
  }
  emit picked(items, m_pressModifiers, m_windowPick, click);
}

Selection OcctViewer::windowItemsOfOneKind(std::size_t& owners) {
  // What the window held, in OCCT's order, then what it held by the boxes
  // (decideWindowByBounds), each with its kind (no name asked yet).
  std::vector<occ::handle<SelectMgr_EntityOwner>> held;
  std::vector<SelectKind> kinds;
  const auto hold = [this, &held, &kinds](const occ::handle<SelectMgr_EntityOwner>& owner) {
    if (const std::optional<SelectKind> kind = ownerKind(owner)) {
      held.push_back(owner);
      kinds.push_back(*kind);
    }
  };
  for (m_context->InitSelected(); m_context->MoreSelected(); m_context->NextSelected()) {
    hold(m_context->SelectedOwner());
  }
  for (const occ::handle<SelectMgr_EntityOwner>& owner : m_windowInside) {
    hold(owner);
  }
  owners = static_cast<std::size_t>(m_context->NbSelected()) + m_windowInside.size();
  // Kind by kind as preferredKind tries them: the first kind of which the
  // filter takes an item is the one the selection keeps, as it was when
  // every owner was tested and named and the others dropped afterwards.
  // (accepts names the owner: itemFor then answers from m_windowNames.)
  return itemsOfFirstKind(kinds, [this, &held](std::size_t i) -> std::optional<SelectionItem> {
    return accepts(held[i]) ? itemFor(held[i]) : std::nullopt;
  });
}

void OcctViewer::setKeepsBusyClicks(bool keeps) {
  m_keepsBusyClicks = keeps;
  if (!keeps) {
    dropSuspendedClick();
  }
}

void OcctViewer::dropSuspendedClick() {
  if (m_suspendedClick) {
    m_suspendedClick.reset();
    qDebug().noquote() << QStringLiteral("Click while the model computed: dropped, no pick input takes it now");
  }
}

void OcctViewer::takeSuspendedClick() {
  if (!m_suspendedClick || m_pickingSuspended) {
    return; // none, or another job holds picking: kept for its end
  }
  const SuspendedClick held = *m_suspendedClick;
  m_suspendedClick.reset();
  // Where the click was shows something else once the view moved (turned,
  // zoomed, resized): it picks nothing then, as it did.
  const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
  const double room = Precision::Confusion() * std::max(1.0, std::abs(held.scale));
  const bool moved = held.size != size() || camera->Eye().Distance(held.eye) > room ||
                     camera->Center().Distance(held.center) > room ||
                     std::abs(camera->Scale() - held.scale) > room;
  Selection items;
  if (!moved && !isCovered(held.position)) {
    if (std::optional<SelectionItem> item = itemAt(held.position)) {
      items.append(*item);
    }
    ResetPreviousMoveTo(); // the hover picks again as before
  }
  qDebug().noquote() << QStringLiteral("Click while the model computed: %1")
                            .arg(moved ? QStringLiteral("dropped, the view moved")
                                 : items.isEmpty() ? QStringLiteral("nothing there")
                                                   : QStringLiteral("taken, %1").arg(items.first().logDescription()));
  // As a click there now: what it refused can still be told
  // (takeRefusedClick).
  m_clickPosition = held.position;
  m_clickPickedNothing = items.isEmpty();
  emit picked(items, held.modifiers, false, held.click);
}

bool OcctViewer::dropPendingWindow() {
  // m_windowSelecting holds from the window's release to its pick
  // (OnSelectionChanged), which comes before the next left press at the
  // latest (applyPendingWindow).
  if (!m_windowPick || !m_windowSelecting) {
    return false;
  }
  for (const auto type : {AIS_ViewInputBufferType_UI, AIS_ViewInputBufferType_GL}) {
    AIS_ViewInputBuffer& input = ChangeInputBuffer(type);
    // As cancelPointerInteraction: the rubber-band tool stays for the next
    // frame, which removes its rectangle.
    input.Selection.Points.Clear();
    input.Selection.Scheme = AIS_SelectionScheme_UNKNOWN;
    input.Selection.ToApplyTool = false;
  }
  m_windowPick = false;
  m_windowSelecting = false;
  restoreWindowDecided();
  qDebug().noquote() << QStringLiteral("Window selection dropped: Esc before its pick");
  requestFrame();
  return true;
}

void OcctViewer::applyPendingWindow() {
  if (!m_windowPick || !m_windowSelecting || m_glLostForGood) {
    return;
  }
  // Released, but not taken by a frame yet: still in the input's buffer, or
  // in the frame's when that frame failed before its pick. A left drag that
  // drew no window (one that navigates) has none in either.
  const auto waits = [](const AIS_ViewInputBuffer& input) {
    return input.Selection.ToApplyTool && input.Selection.Tool == AIS_ViewSelectionTool_RubberBand;
  };
  AIS_ViewInputBuffer& queued = ChangeInputBuffer(AIS_ViewInputBufferType_UI);
  AIS_ViewInputBuffer& frame = ChangeInputBuffer(AIS_ViewInputBufferType_GL);
  if (!waits(queued) && !waits(frame)) {
    return;
  }
  // The window's band goes with its pick: its OpenGL resources in the
  // context they were made in, as in a frame.
  makeCurrent();
  const ViewGlCurrent current(*this);
  if (!current.ok()) {
    return;
  }
  if (waits(queued)) {
    // As OCCT's flushBuffers hands the selection to the frame. Only the
    // selection: a fit, a zoom or an orbit asked for since the last frame
    // stays queued for the next one, so the window is picked in the view it
    // was drawn over.
    frame.Selection.Tool = queued.Selection.Tool;
    frame.Selection.Scheme = queued.Selection.Scheme;
    frame.Selection.Points = queued.Selection.Points;
    frame.Selection.ToApplyTool = true;
    queued.Selection.ToApplyTool = false;
    queued.Selection.Points.Clear();
  }
  qDebug().noquote() << QStringLiteral("Window selection applied before the next press: its frame had not come yet");
  // An exception that leaves a Qt event handler ends the application.
  try {
    handleSelectionPoly(m_context, m_view);
  } catch (const Standard_Failure& failure) {
    qWarning() << "OCCT view event failed:" << failure.what();
  } catch (const std::exception& failure) {
    qWarning() << "OCCT view event failed:" << failure.what();
  }
  requestFrame();
}

void OcctViewer::windowSelectionApplied() {
  if (!m_windowClock.isValid()) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Timing window selection applied: %1 ms")
                            .arg(static_cast<double>(m_windowClock.nsecsElapsed()) / 1.0e6, 0, 'f', 2);
  m_windowShowPending = true;
  requestFrame();
}

// ---------------------------------------------------------------------------
// Camera

void OcctViewer::lookAtSketchPlane(bool saveCamera, const TopoDS_Shape& face) {
  if (saveCamera) {
    beginSketchView(face, true);
    return;
  }
  // Look At: where the view is going first (an animation ended at its end,
  // a pending fit made), so that neither moves the camera afterwards.
  settleCamera();
  if (m_savedCamera.IsNull()) {
    m_savedCamera = new Graphic3d_Camera();
    m_savedCamera->Copy(m_view->Camera());
  }
  turnToSketchPlane(false, face);
}

void OcctViewer::beginSketchView(const TopoDS_Shape& face, bool turn) {
  // Where the view is going: an animation ended at its end, a pending fit
  // made (a new design's), so that neither moves the camera afterwards.
  settleCamera();
  // Saved whether the view turns or not: Finish Sketch and Cancel Sketch
  // put back the view the sketch was opened from either way (mitcad#5163).
  m_savedCamera = new Graphic3d_Camera();
  m_savedCamera->Copy(m_view->Camera());
  m_editingSketch2d = true;
  if (!turn) {
    // A plane seen (nearly) edge-on cannot be drawn on: its points under
    // the pointer run off to the horizon. Within kSketchEdgeOnDegrees of
    // that the view turns as with the preference on.
    const double facing = std::abs(m_view->Camera()->Direction().Dot(m_sketchPlane.Direction()));
    constexpr double kDegree = 3.14159265358979323846 / 180.0;
    if (facing < std::sin(kSketchEdgeOnDegrees * kDegree)) {
      qDebug().noquote() << QStringLiteral("Sketch view turned: plane seen edge-on");
      turn = true;
    }
  }
  if (turn) {
    turnToSketchPlane(true, face);
    return;
  }
  // The view the user had: eye, target and up as they are, no glide. Only
  // the projection follows the 2D rule (Perspective with Orthographic
  // Faces is orthographic in a 2D sketch, also seen at an angle); picks are
  // ray to plane (sketchPlanePoint), so the tools draw on the plane.
  qDebug().noquote() << QStringLiteral("Sketch view kept: the preference is off");
  followFacesInView();
  cameraMoved();
  sceneChanged();
}

void OcctViewer::turnToSketchPlane(bool saveCamera, const TopoDS_Shape& face) {
  // A fit moves the camera's centre off what the middle of the free area
  // shows (fitToFreeArea), and a turn about that centre took the sketch's
  // origin off the middle in a direction of each plane's own (mitcad#738).
  // The view turns about the point to show in the middle instead. Entering
  // a sketch (`saveCamera`) shows its origin there while the view shows
  // nothing (no bodies, no sketches), or shows only sketches and the origin
  // is in the free area. Otherwise, and always for Look At, the view keeps
  // its middle: what the middle of the free area shows, on the sketch plane
  // (a pan to a far part of a sketch stays; a sketch on a face keeps that
  // face in view, also when its origin is a corner of the face).
  const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
  const gp_Pnt origin = m_sketchPlane.Location();
  const gp_Dir& normal = m_sketchPlane.Direction();
  bool onOrigin = false;
  if (saveCamera && bodiesBox().IsVoid()) {
    const bool sketchesShown =
        std::any_of(m_sketchEntities.begin(), m_sketchEntities.end(), [this](const occ::handle<AIS_Shape>& object) {
          return !object.IsNull() && m_context->IsDisplayed(object);
        });
    const bool inFront =
        camera->IsOrthographic() || gp_Vec(camera->Eye(), origin).Dot(gp_Vec(camera->Direction())) > 0.0;
    onOrigin = !sketchesShown || (inFront && freeArea().contains(toWidgetF(origin)));
  }
  gp_Pnt centre = origin;
  bool onFace = false;
  if (!onOrigin) {
    const gp_Pnt middle = camera->Center().Translated(freeAreaShift(camera).Reversed());
    const gp_Vec along(normal);
    centre = middle.Translated(along * -gp_Vec(origin, middle).Dot(along));
    // A face seen at a steep angle (mitcad#772): the middle, at the
    // camera's depth, projected along the normal can lie far from the face
    // in its plane, and the face would leave the view after the turn.
    // Entering a sketch on it then shows the middle of the face's box.
    if (saveCamera && !face.IsNull()) {
      bool onIt = false;
      Bnd_Box box;
      for (TopExp_Explorer faces(face, TopAbs_FACE); faces.More() && !onIt; faces.Next()) {
        const TopoDS_Face& one = TopoDS::Face(faces.Current());
        BRepBndLib::Add(one, box);
        try {
          const double tolerance = std::max(BRep_Tool::Tolerance(one), Precision::Confusion());
          const TopAbs_State state = BRepClass_FaceClassifier(one, centre, tolerance).State();
          onIt = state == TopAbs_IN || state == TopAbs_ON;
        } catch (const Standard_Failure&) {
          // A face without a surface to classify on: its box counts.
        }
      }
      if (!onIt && !box.IsVoid()) {
        double x0 = 0.0;
        double y0 = 0.0;
        double z0 = 0.0;
        double x1 = 0.0;
        double y1 = 0.0;
        double z1 = 0.0;
        box.Get(x0, y0, z0, x1, y1, z1);
        const gp_Pnt boxMiddle((x0 + x1) / 2.0, (y0 + y1) / 2.0, (z0 + z1) / 2.0);
        centre = boxMiddle.Translated(along * -gp_Vec(origin, boxMiddle).Dot(along));
        onFace = true;
      }
    }
  }
  // Turned to the plane about that point (the view looks against the
  // normal, the sketch's y up), at the same distance (one of its own for an
  // eye on its centre, mitcad#1009); then that point is moved to the middle
  // of the free area as a fit moves it there, without the fit's zoom. Never
  // an exception out of the Sketch Palette's Look At button's slot
  // (mitcad#773). The view goes there as the other camera moves do
  // (moveCamera, mitcad#4293): with Smooth view transitions on it glides
  // there from where it is, otherwise it jumps.
  occ::handle<Graphic3d_Camera> end = new Graphic3d_Camera();
  end->Copy(camera);
  const bool moved = runViewOperation(QStringLiteral("look at the sketch"), [this, &end, &centre, &normal] {
    const double distance = turnDistance(end->Distance(), centre);
    end->SetEyeAndCenter(centre.Translated(gp_Vec(normal) * distance), centre);
    end->SetUp(m_sketchPlane.YDirection());
    end->OrthogonalizeUp();
    followFaces(*end);
    const gp_Vec move = freeAreaShift(end);
    end->SetEyeAndCenter(end->Eye().Translated(move), end->Center().Translated(move));
    m_viewStep = "the camera's move";
    moveCamera(end);
    startSketchGlide();
  });
  // Where the view goes (the glide's end, never changed here), or where it
  // stayed when the move failed.
  const occ::handle<Graphic3d_Camera>& goal = moved ? end : camera;
  // For UI tests: the side of the view cube the sketch is seen from
  // (mitcad#1060: a new sketch on XY from TOP, on YZ from RIGHT, on XZ
  // from FRONT), on entering the sketch and on Look At. Where the view
  // goes, also while it glides there.
  const gp_Dir seenAlong = goal->Direction();
  qDebug().noquote() << QStringLiteral("Sketch plane seen from %1 (along %2)")
                            .arg(cubeSideSeenFrom(seenAlong), vectorText(seenAlong.XYZ()));
  // For UI tests: the sketch's origin and the free area's middle in the
  // window (the same place when the view centred on the origin), with the
  // camera the view goes to.
  const QPointF offset(mapTo(window(), QPoint(0, 0)));
  const gp_Pnt ndc = goal->Project(origin);
  const QPointF at = QPointF((ndc.X() + 1.0) * 0.5 * width(), (1.0 - ndc.Y()) * 0.5 * height()) + offset;
  const QPointF free = freeArea().center() + offset;
  qDebug().noquote() << QStringLiteral("Sketch plane centred on %1: origin at %2,%3; free area centre at %4,%5")
                            .arg(onOrigin ? QStringLiteral("the origin")
                                 : onFace ? QStringLiteral("the sketch's face")
                                          : QStringLiteral("the view's middle"))
                            .arg(at.x(), 0, 'f', 2)
                            .arg(at.y(), 0, 'f', 2)
                            .arg(free.x(), 0, 'f', 2)
                            .arg(free.y(), 0, 'f', 2);
  cameraMoved();
  sceneChanged();
}

void OcctViewer::useModelCameraProjection() {
  if (m_editingSketch2d) {
    m_editingSketch2d = false;
    followFacesInView();
  }
}

void OcctViewer::restoreCamera() {
  m_editingSketch2d = false;
  endViewAnimation();
  if (!m_savedCamera.IsNull()) {
    const CameraProjection projection = cameraProjection();
    Graphic3d_Camera& camera = *m_view->Camera();
    // Use the current OCCT viewport dimensions. The camera can still have
    // the old aspect when a resize and Finish Sketch arrive together.
    if (!m_view->Window().IsNull()) {
      int pixelsWide = 0;
      int pixelsHigh = 0;
      m_view->Window()->Size(pixelsWide, pixelsHigh);
      if (pixelsWide > 0 && pixelsHigh > 0) {
        camera.SetAspect(static_cast<double>(pixelsWide) / pixelsHigh);
      }
    }
    // Fit the height of the saved view to the current aspect (mitcad#1996).
    mitcad::copyCameraKeepingAspect(camera, m_savedCamera);
    m_savedCamera.Nullify();
    // Anaglyph 3D switched in the sketch stays as it is (mitcad#1449).
    keepProjection(camera);
    // A projection chosen while editing also applies to the restored view.
    if (!m_anaglyph && !m_orthographicFaces &&
        camera.IsOrthographic() != (projection == CameraProjection::Orthographic)) {
      mitcad::setProjectionKeepingHeight(camera, projection == CameraProjection::Orthographic);
    }
    logRestoredCamera();
  }
  cameraMoved();
  sceneChanged();
}

void OcctViewer::logRestoredCamera() const {
  const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
  if (m_view->Window().IsNull()) {
    return;
  }
  int pixelsWide = 0;
  int pixelsHigh = 0;
  m_view->Window()->Size(pixelsWide, pixelsHigh);
  // A circle at the target across a quarter of the height the view shows,
  // its extent across and up the view in pixels: equal when the camera's
  // aspect is the view's.
  const double radius = 0.125 * camera->ViewDimensions().Y();
  const gp_Dir up = camera->Up();
  const gp_Dir right = camera->Direction().Crossed(up);
  const gp_Pnt centre = camera->Project(camera->Center());
  const gp_Pnt across = camera->Project(camera->Center().Translated(gp_Vec(right) * radius));
  const gp_Pnt upward = camera->Project(camera->Center().Translated(gp_Vec(up) * radius));
  const double circleWidth = std::abs(across.X() - centre.X()) * pixelsWide;
  const double circleHeight = std::abs(upward.Y() - centre.Y()) * pixelsHigh;
  const double viewAspect = pixelsHigh > 0 ? double(pixelsWide) / double(pixelsHigh) : 0.0;
  const bool viewsAspect = viewAspect > 0.0 && std::abs(camera->Aspect() - viewAspect) <= 1e-3 * viewAspect;
  const bool round = std::abs(circleWidth - circleHeight) <= std::max(0.5, 1e-3 * std::max(circleWidth, circleHeight));
  qDebug().noquote() << QStringLiteral("View: camera restored, aspect %1 for a view of %2x%3 px (%4), a circle drawn "
                                       "%5 x %6 px (%7)")
                            .arg(camera->Aspect(), 0, 'f', 4)
                            .arg(pixelsWide)
                            .arg(pixelsHigh)
                            .arg(viewsAspect ? QStringLiteral("the view's aspect") : QStringLiteral("another aspect"))
                            .arg(circleWidth, 0, 'f', 2)
                            .arg(circleHeight, 0, 'f', 2)
                            .arg(round ? QStringLiteral("round") : QStringLiteral("squashed"));
}

void OcctViewer::keepCamera() {
  settleCamera();
  m_savedCamera.Nullify();
  sceneChanged();
}

void OcctViewer::fitAll() {
  // A glide still on its way (Home, a standard view, a saved view) ends
  // where it was going first: its next steps would put back the camera the
  // fit made, and the Fit would be lost (F6 at once after Home, which a
  // design opened at its Home view glides through in place, mitcad#2671).
  stopTurntable(QStringLiteral("Fit")); // mitcad#3249
  endCameraGlide();
  m_fitPending = true;
  m_framingNewDesign = false;
  requestFrame();
}

void OcctViewer::zoomFitted(double factor) {
  settleCamera(); // the pending fit made now
  if (!std::isfinite(factor) || !(factor > 0.0) || std::abs(factor - 1.0) < 1e-9) {
    return; // 100 %: the fit as it is
  }
  zoomAboutFreeMiddle(factor, QStringLiteral("zoom the fit"));
}

bool OcctViewer::zoomToVisibleHeight(double height) {
  if (m_view.IsNull() || !std::isfinite(height) || !(height > 0.0)) {
    return false;
  }
  stopTurntable(QStringLiteral("Zoom to Scale"));
  settleCamera(); // a glide, a wheel's zoom and a pending fit made now
  const double shown = visibleHeight();
  if (!std::isfinite(shown) || !(shown > 0.0)) {
    return false;
  }
  const double factor = shown / height;
  if (std::abs(factor - 1.0) > 1e-12) {
    zoomAboutFreeMiddle(factor, QStringLiteral("zoom to scale"));
  }
  return true;
}

QSize OcctViewer::viewPixelSize() const {
  if (m_view.IsNull() || m_view->Window().IsNull()) {
    return {};
  }
  int width = 0;
  int height = 0;
  m_view->Window()->Size(width, height);
  return {width, height};
}

void OcctViewer::zoomAboutFreeMiddle(double factor, const QString& operation) {
  runViewOperation(operation, [this, factor] {
    const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
    // What the middle of the free area shows (as lookAtSketchPlane finds
    // it) stays there: the camera's centre is that point moved by the free
    // area's shift, which scales with the zoom.
    const gp_Pnt middle = camera->Center().Translated(freeAreaShift(camera).Reversed());
    if (camera->IsOrthographic()) {
      camera->SetScale(camera->Scale() / factor);
    } else {
      camera->SetDistance(camera->Distance() / factor);
    }
    const gp_Pnt centre = middle.Translated(freeAreaShift(camera));
    const gp_Vec move(camera->Center(), centre);
    camera->SetEyeAndCenter(camera->Eye().Translated(move), centre);
  });
  m_view->Invalidate();
  cameraMoved();
  requestFrame();
}

namespace {

// Looks along the default view's direction (view/DefaultView.hpp, Z up)
// at the origin, from the eye's distance to it, the origin kept where it
// was in the view: as V3d_View::SetProj turns to one of its orientations
// (mitcad#1698). The fit that follows frames what is shown.
void lookAlongDefaultView(V3d_View& view) {
  const occ::handle<Graphic3d_Camera>& camera = view.Camera();
  const gp_Pnt originInView = camera->ConvertWorld2View(gp::Origin());
  double distance = camera->Eye().Distance(gp::Origin());
  if (distance <= Precision::Confusion()) {
    distance = camera->Distance();
  }
  const gp_Dir direction = defaultViewDirection();
  camera->SetEyeAndCenter(gp::Origin().Translated(gp_Vec(direction) * -distance), gp::Origin());
  camera->SetUp(defaultViewUp());
  camera->OrthogonalizeUp();
  view.Panning(originInView.X(), originInView.Y());
}

} // namespace

void OcctViewer::frameNewDesign(bool defaultView) {
  // From the front right and above, Z up, whatever the view looked at
  // before (Top, a sketch plane, another design's view): the default view,
  // a few degrees off the isometric one, so that the origin a new design
  // shows (mitcad#1683) has its planes apart (mitcad#1698); with
  // MITCAD_NEW_DESIGN_VIEW=0, the exact isometric view of the start the UI
  // tests were written for. Never Top: mitcad#1683 opened new designs
  // looking at Top, which was not wanted (mitcad#1809). The framing waits
  // for the next frame, so that it is made at the view's size then.
  AbortViewAnimation();
  m_view->SetProj(V3d_TypeOfOrientation_Zup_AxoRight);
  if (defaultView) {
    lookAlongDefaultView(*m_view);
  }
  m_logNewDesignLook = defaultView;
  m_fitPending = true;
  m_framingNewDesign = true;
  requestFrame();
}

double OcctViewer::visibleHeight() const { return m_view->Camera()->ViewDimensions().Y(); }

QSizeF OcctViewer::visibleSize() const {
  if (m_view.IsNull()) {
    return {};
  }
  // At the camera's distance: the target's depth in perspective.
  const gp_XYZ extent = m_view->Camera()->ViewDimensions();
  return {extent.X(), extent.Y()};
}

void OcctViewer::frameBox(const Bnd_Box& box) {
  if (box.IsVoid()) {
    return;
  }
  stopTurntable(QStringLiteral("Fit")); // mitcad#3249
  AbortViewAnimation();
  m_fitPending = false;
  m_framingNewDesign = false;
  occ::handle<Graphic3d_Camera> fitted = new Graphic3d_Camera();
  fitted->Copy(m_view->Camera());
  if (!m_view->FitMinMax(fitted, box, 0.15, 10.0 * Precision::Confusion())) {
    return;
  }
  keepEyeOffCentre(*fitted);
  fitToFreeArea(fitted);
  m_view->Camera()->Copy(fitted);
  m_view->Invalidate();
  cameraMoved();
  requestFrame();
}

namespace {

// The least move (pixels) that brings `shown` inside `free`, along each
// axis; centred along one where it is larger.
QPointF leastShiftInto(const QRectF& shown, const QRectF& free) {
  const auto along = [](double low, double high, double freeLow, double freeHigh) {
    if (high - low > freeHigh - freeLow) {
      return (freeLow + freeHigh) / 2.0 - (low + high) / 2.0;
    }
    if (low < freeLow) {
      return freeLow - low;
    }
    if (high > freeHigh) {
      return freeHigh - high;
    }
    return 0.0;
  };
  return {along(shown.left(), shown.right(), free.left(), free.right()),
          along(shown.top(), shown.bottom(), free.top(), free.bottom())};
}

} // namespace

occ::handle<Graphic3d_Camera> OcctViewer::pannedCamera(const QPointF& shift) const {
  if (height() <= 0) {
    return {};
  }
  occ::handle<Graphic3d_Camera> moved = new Graphic3d_Camera();
  moved->Copy(m_view->Camera());
  const gp_XYZ extent = moved->ViewDimensions(moved->Distance());
  const double perPixel = extent.Y() / height();
  const std::optional<gp_Dir> right = crossedDir(moved->Direction(), moved->Up());
  if (!right) {
    return {};
  }
  const gp_Vec move = (gp_Vec(*right) * shift.x() - gp_Vec(moved->Up()) * shift.y()) * -perPixel;
  moved->SetEyeAndCenter(moved->Eye().Translated(move), moved->Center().Translated(move));
  return moved;
}

bool OcctViewer::bringClearOfPanels(const Bnd_Box& box, bool fit) {
  if (box.IsVoid() || (!fit && m_covered.empty()) || width() <= 0 || height() <= 0) {
    return false;
  }
  const QRectF shown = screenBox(box);
  const QRectF free = freeArea().adjusted(12, 12, -12, -12);
  if (free.isEmpty() || free.contains(shown)) {
    return false;
  }
  if (fit && (shown.width() > free.width() || shown.height() > free.height())) {
    qDebug().noquote() << QStringLiteral("View fitted: the parts clear of the panels");
    frameBox(box);
    return true;
  }
  // The least move that brings it in (centred when it is larger).
  const QPointF shift = leastShiftInto(shown, free);
  if (std::abs(shift.x()) < 1.0 && std::abs(shift.y()) < 1.0) {
    return false;
  }
  const occ::handle<Graphic3d_Camera> moved = pannedCamera(shift);
  if (moved.IsNull()) {
    return false; // no screen axes to move along (mitcad#773)
  }
  qDebug().noquote() << QStringLiteral("View moved %1,%2 px: the part clear of the panels")
                            .arg(qRound(shift.x()))
                            .arg(qRound(shift.y()));
  moveCamera(moved);
  return true;
}

void OcctViewer::shiftView(const gp_Vec& move) {
  if (!isFinite(move.XYZ()) || move.Magnitude() <= Precision::Confusion()) {
    return;
  }
  // From where the view is going, so that the shift is not lost to an
  // animation's end.
  settleCamera();
  occ::handle<Graphic3d_Camera> moved = new Graphic3d_Camera();
  moved->Copy(m_view->Camera());
  moved->SetEyeAndCenter(moved->Eye().Translated(move), moved->Center().Translated(move));
  m_view->Camera()->Copy(moved);
  m_view->Invalidate();
  cameraMoved();
  requestFrame();
}

bool OcctViewer::showInFreeArea(const Bnd_Box& box, const QString& what) {
  if (box.IsVoid() || width() <= 0 || height() <= 0) {
    return false;
  }
  // Where the view is going: an animation ended, a pending fit made.
  settleCamera();
  // The free area below the cube where the cube reaches into it (the
  // Docked layout, a tall card on the right that moved the cube left); a
  // cube moved elsewhere leaves the largest part beside it (mitcad#3347).
  QRectF area = freeArea();
  const QRectF cube = cubeArea();
  if (m_context->IsDisplayed(m_orientationCube) && cube.intersects(area)) {
    if (m_cubePlace.isDefault()) {
      area.setTop(std::max(area.top(), cube.bottom() + 1.0));
    } else {
      area = largestPartBeside(area, cube);
    }
  }
  if (area.height() < 0.3 * height()) {
    area = freeArea(); // a low view keeps the cards' free area
  }
  const QRectF inside = area.adjusted(12, 12, -12, -12);
  bool fitted = false;
  if (!inside.contains(screenBox(box))) {
    occ::handle<Graphic3d_Camera> camera = new Graphic3d_Camera();
    camera->Copy(m_view->Camera());
    if (m_view->FitMinMax(camera, box, 0.15, 10.0 * Precision::Confusion())) {
      keepEyeOffCentre(*camera);
      fitToArea(camera, area);
      AbortViewAnimation();
      m_fitPending = false;
      m_framingNewDesign = false;
      m_view->Camera()->Copy(camera);
      m_view->Invalidate();
      cameraMoved();
      requestFrame();
      fitted = true;
    }
  }
  // In window coordinates, as the UI tests' other places.
  const QPointF corner = mapTo(window(), QPoint(0, 0));
  const QRectF shown = screenBox(box).translated(corner);
  const QRectF free = inside.translated(corner);
  const auto place = [](const QPointF& at) {
    return QStringLiteral("%1,%2").arg(qRound(at.x())).arg(qRound(at.y()));
  };
  qDebug().noquote() << QStringLiteral("View for %1: %2; the box at %3 to %4, the area at %5 to %6 (%7)")
                            .arg(what, fitted ? QStringLiteral("fitted") : QStringLiteral("kept"),
                                 place(shown.topLeft()), place(shown.bottomRight()), place(free.topLeft()),
                                 place(free.bottomRight()),
                                 free.contains(shown) ? QStringLiteral("inside") : QStringLiteral("outside"));
  return fitted;
}

bool OcctViewer::panClearOfCards(const Bnd_Box& box, const QString& what) {
  if (box.IsVoid() || width() <= 0 || height() <= 0) {
    return false;
  }
  // From where the view is going: an animation ended, a pending fit (a new
  // design's framing) made.
  settleCamera();
  // The free area below the cube where the cube reaches into it, as
  // showInFreeArea keeps it (beside a moved cube, mitcad#3347).
  QRectF area = freeArea();
  const QRectF cube = cubeArea();
  if (m_context->IsDisplayed(m_orientationCube) && cube.intersects(area)) {
    if (m_cubePlace.isDefault()) {
      area.setTop(std::max(area.top(), cube.bottom() + 1.0));
    } else {
      area = largestPartBeside(area, cube);
    }
  }
  if (area.height() < 0.3 * height()) {
    area = freeArea(); // a low view keeps the cards' free area
  }
  const QRectF inside = area.adjusted(12, 12, -12, -12);
  const QRectF shown = screenBox(box);
  if (inside.isEmpty() || inside.contains(shown) || !shown.intersects(QRectF(0.0, 0.0, width(), height())) ||
      shown.width() > inside.width() || shown.height() > inside.height()) {
    return false;
  }
  const QPointF shift = leastShiftInto(shown, inside);
  if (std::abs(shift.x()) < 1.0 && std::abs(shift.y()) < 1.0) {
    return false;
  }
  const occ::handle<Graphic3d_Camera> moved = pannedCamera(shift);
  if (moved.IsNull()) {
    return false;
  }
  // In window coordinates, as the UI tests' other places.
  const QPointF corner = mapTo(window(), QPoint(0, 0));
  const QRectF placed = shown.translated(shift + corner);
  const QRectF free = inside.translated(corner);
  const auto place = [](const QPointF& at) {
    return QStringLiteral("%1,%2").arg(qRound(at.x())).arg(qRound(at.y()));
  };
  qDebug().noquote() << QStringLiteral("View for %1: moved %2,%3 px; the box at %4 to %5, the area at %6 to %7")
                            .arg(what)
                            .arg(qRound(shift.x()))
                            .arg(qRound(shift.y()))
                            .arg(place(placed.topLeft()), place(placed.bottomRight()), place(free.topLeft()),
                                 place(free.bottomRight()));
  moveCamera(moved);
  return true;
}

QRectF OcctViewer::screenBox(const Bnd_Box& box) const {
  double x0 = 0.0;
  double y0 = 0.0;
  double z0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;
  double z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  QRectF shown;
  for (const double x : {x0, x1}) {
    for (const double y : {y0, y1}) {
      for (const double z : {z0, z1}) {
        const QPointF at = toWidgetF(gp_Pnt(x, y, z));
        shown = shown.isNull() ? QRectF(at, QSizeF(0.001, 0.001)) : shown.united(QRectF(at, QSizeF(0.001, 0.001)));
      }
    }
  }
  return shown;
}

Bnd_Box OcctViewer::bodiesBox() const {
  Bnd_Box box;
  for (const auto& [key, entry] : m_bodies) {
    if (entry.object.IsNull() || entry.ghosted || entry.style != BodyDisplay::Style::Normal ||
        !m_context->IsDisplayed(entry.object)) {
      continue;
    }
    BRepBndLib::Add(entry.object->Shape().Moved(entry.placement), box);
  }
  return box;
}

QRectF OcctViewer::previewScreenBox() const {
  Bnd_Box box;
  for (const auto& [key, entry] : m_bodies) {
    const bool preview = entry.style == BodyDisplay::Style::New || entry.style == BodyDisplay::Style::Tool ||
                         entry.style == BodyDisplay::Style::CutTool;
    if (preview && !entry.object.IsNull() && m_context->IsDisplayed(entry.object)) {
      BRepBndLib::Add(entry.object->Shape().Moved(entry.placement), box);
    }
  }
  if (!m_preview.IsNull() && m_context->IsDisplayed(m_preview)) {
    BRepBndLib::Add(m_preview->Shape(), box);
  }
  if (!m_previewGuide.IsNull() && m_context->IsDisplayed(m_previewGuide)) {
    BRepBndLib::Add(m_previewGuide->Shape(), box);
  }
  if (!m_previewReach.IsNull() && m_context->IsDisplayed(m_previewReach)) {
    BRepBndLib::Add(m_previewReach->Shape(), box);
  }
  return box.IsVoid() ? QRectF() : screenBox(box);
}

QImage OcctViewer::grabFramebuffer() {
  if (m_glLostForGood) {
    return QImage();
  }
  return QOpenGLWidget::grabFramebuffer();
}

QImage OcctViewer::grabWithoutPreviews() {
  std::vector<std::pair<occ::handle<AIS_Shape>, int>> hidden;
  for (const auto& [key, entry] : m_bodies) {
    const bool preview = entry.style == BodyDisplay::Style::New || entry.style == BodyDisplay::Style::Tool ||
                         entry.style == BodyDisplay::Style::CutTool;
    if (preview && !entry.object.IsNull() && m_context->IsDisplayed(entry.object)) {
      hidden.emplace_back(entry.object, static_cast<int>(AIS_Shaded));
    }
  }
  if (!m_preview.IsNull() && m_context->IsDisplayed(m_preview)) {
    hidden.emplace_back(m_preview, m_previewMode);
  }
  if (!m_previewGuide.IsNull() && m_context->IsDisplayed(m_previewGuide)) {
    hidden.emplace_back(m_previewGuide, static_cast<int>(AIS_WireFrame));
  }
  if (!m_previewReach.IsNull() && m_context->IsDisplayed(m_previewReach)) {
    hidden.emplace_back(m_previewReach, static_cast<int>(AIS_WireFrame));
  }
  for (const auto& [object, mode] : hidden) {
    m_context->Erase(object, false);
  }
  m_view->Invalidate();
  const QImage frame = grabFramebuffer();
  for (const auto& [object, mode] : hidden) {
    m_context->Display(object, mode, -1, false);
    activatePicking(object);
  }
  m_view->Invalidate();
  requestFrame();
  return frame;
}

void OcctViewer::setSeeThroughCulling(bool on) {
  if (on == m_cullSeeThrough) {
    return;
  }
  m_cullSeeThrough = on;
  qDebug().noquote() << QStringLiteral("View see-through culling %1 (test)")
                            .arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  redrawBodies();
}

void OcctViewer::logPreviewLook(const QString& what, bool culled) {
  const QString look = QStringLiteral("View preview (%1): %2").arg(what, seeThroughLook(m_preview, culled));
  if (look != m_loggedPreviewLook) {
    m_loggedPreviewLook = look;
    qDebug().noquote() << look;
  }
}

void OcctViewer::startSketchGlide() {
  const occ::handle<AIS_AnimationCamera>& animation = ViewAnimation();
  m_sketchGlide = !animation.IsNull() && !animation->IsStopped();
  m_sketchGlideClockPending = m_sketchGlide;
  m_sketchGlideBetween = 0;
  if (m_sketchGlide) {
    qDebug().noquote() << QStringLiteral("Sketch view glide started");
  }
}

void OcctViewer::finishSketchGlide(const QString& how) {
  if (!m_sketchGlide) {
    return;
  }
  m_sketchGlide = false;
  m_sketchGlideClockPending = false;
  // For UI tests (mitcad#4293): the frames that showed a camera between
  // the view before and the sketch's.
  qDebug().noquote() << QStringLiteral("Sketch view glide %1: %2 frame(s) between the views")
                            .arg(how)
                            .arg(m_sketchGlideBetween);
}

void OcctViewer::endSketchGlideForInput() {
  const occ::handle<AIS_AnimationCamera>& animation = ViewAnimation();
  if (!m_sketchGlide || animation.IsNull() || animation->IsStopped()) {
    return;
  }
  finishSketchGlide(QStringLiteral("ended at its end by input"));
  endCameraGlide();
  requestFrame();
}

void OcctViewer::endCameraGlide() {
  finishSketchGlide(QStringLiteral("ended at its end"));
  const occ::handle<AIS_AnimationCamera>& animation = ViewAnimation();
  if (!animation.IsNull() && !animation->IsStopped()) {
    const occ::handle<Graphic3d_Camera> end = animation->CameraEnd();
    AbortViewAnimation();
    if (!end.IsNull()) {
      m_view->Camera()->Copy(end);
    }
    m_view->Invalidate();
    cameraMoved();
  }
}

void OcctViewer::settleCamera() {
  endCameraGlide();
  finishWheelGlide(); // the rest of a wheel's zoom with the next frame (mitcad#3367)
  if (m_fitPending) {
    applyPendingFit(); // as the next frame would (paintGL)
    cameraMoved();
  }
  requestFrame();
}

void OcctViewer::fitPending(const occ::handle<Graphic3d_Camera>& camera) const {
  followFaces(*camera); // mitcad#2473, as fitCamera
  if (m_framingNewDesign) {
    frameOrigin(camera);
  } else {
    fitCamera(camera);
  }
}

void OcctViewer::applyPendingFit() {
  fitPending(m_view->Camera());
  m_view->ZFitAll();
  m_view->Invalidate();
  m_fitPending = false;
  m_fitMade = true;
  if (m_framingNewDesign) {
    m_framingNewDesign = false;
    // For reports and UI tests (mitcad#1000): the same scale at any size.
    qInfo().noquote() << QStringLiteral("View: new design framed, scale %1 mm per view height at %2")
                             .arg(visibleHeight(), 0, 'f', 3)
                             .arg(viewSizeText(*this));
    if (m_logNewDesignLook) {
      m_logNewDesignLook = false;
      logNewDesignLook();
    }
  } else {
    // For UI tests (mitcad#4768): the model height a fit of what is shown
    // frames (Fit, the design's first bodies), at any view size the same.
    qDebug().noquote() << QStringLiteral("View: fitted, scale %1 mm per view height").arg(visibleHeight(), 0, 'f', 3);
  }
}

void OcctViewer::logNewDesignLook() const {
  // For UI tests (mitcad#1683, mitcad#1809): where a new design looks and
  // where its origin is, in window coordinates as the tests' other places.
  const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
  const auto direction = [](const gp_Dir& d) {
    // Rounded, so that -0 and rounding noise read as 0.
    const auto component = [](double value) { return QString::number(std::round(value * 1000.0) / 1000.0 + 0.0); };
    return QStringLiteral("%1,%2,%3").arg(component(d.X()), component(d.Y()), component(d.Z()));
  };
  const QPointF corner = mapTo(window(), QPoint(0, 0));
  const QPointF origin = toWidgetF(gp_Pnt(0.0, 0.0, 0.0)) + corner;
  const QPointF centre = freeArea().center() + corner;
  const auto place = [](const QPointF& at) {
    return QStringLiteral("%1,%2").arg(qRound(at.x())).arg(qRound(at.y()));
  };
  qInfo().noquote() << QStringLiteral("View: new design looks along %1, up %2; the origin at %3, the free area's "
                                      "centre at %4")
                           .arg(direction(camera->Direction()), direction(camera->Up()), place(origin),
                                place(centre));
}

double OcctViewer::fieldOfView() const { return m_view->Camera()->FOVy(); }

void OcctViewer::setFieldOfView(double degrees) {
  if (!std::isfinite(degrees) || !(degrees > 0.0) || !(degrees < 180.0)) {
    return;
  }
  // The field of view in force until a focal length changes (mitcad#1717),
  // so that standard views, Anaglyph 3D's switch and a sketch's camera put
  // back keep it.
  if (m_anaglyph) {
    m_anaglyphFieldOfView = degrees;
  } else {
    m_perspectiveFieldOfView = degrees;
  }
  mitcad::setFieldOfViewKeepingHeight(*m_view->Camera(), degrees);
  m_view->Invalidate();
  cameraMoved();
  requestFrame();
}

void OcctViewer::lookAlong(const gp_Dir& normal, const gp_Dir& up) { turnToFace(normal.Reversed(), up); }

void OcctViewer::lookHome() { goHome(); }

namespace {

// What a fit frames: the shown objects' box, without the Layout Grid
// (mitcad#4768). The grid is an infinite structure about the view's middle
// and reaches three view sizes past it; OCCT's box leaves such a structure
// out but takes its centre once it is 500 m or more across. After a fit
// around a plane 50 m wide, the next Fit then also framed the middle of the
// view before it, and came out twice as wide.
Bnd_Box shownObjectsBox(const occ::handle<V3d_View>& view, const occ::handle<LayoutGrid>& grid) {
  std::vector<occ::handle<PrsMgr_Presentation>> hidden;
  if (!grid.IsNull()) {
    for (const occ::handle<PrsMgr_Presentation>& presentation : grid->Presentations()) {
      if (!presentation.IsNull() && presentation->IsDisplayed()) {
        presentation->SetVisible(false);
        hidden.push_back(presentation);
      }
    }
  }
  const Bnd_Box box = view->View()->MinMaxValues();
  for (const occ::handle<PrsMgr_Presentation>& presentation : hidden) {
    presentation->SetVisible(true);
  }
  return box;
}

} // namespace

void OcctViewer::fitCamera(const occ::handle<Graphic3d_Camera>& fitted) const {
  // Fitted in the projection Perspective with Orthographic Faces gives its
  // direction (mitcad#2473): a turn from a face to a corner fits the
  // perspective it ends in.
  followFaces(*fitted);
  // OCCT's fit bounds can include the datum overlay's anchor or centre
  // even when its structure is infinite. Hide it for this fit and restore
  // it before the next frame, keeping the Browser hover active.
  const auto hover = m_browserDatumStructure;
  const bool hoverWasVisible = !hover.IsNull() && hover->IsDisplayed() && hover->IsVisible();
  const auto restoreHover = qScopeGuard([&] {
    if (hoverWasVisible) {
      hover->SetVisible(true);
    }
  });
  if (hoverWasVisible) {
    hover->SetVisible(false);
  }
  // A construction plane or axis kept at a size on the screen counts only
  // with the point it is scaled about (mitcad#4768). OCCT's box takes just
  // that point, but its fit then widens the view until each such object
  // lies wholly inside (V3d_View::FitMinMax, ConsiderZoomPersistenceObjects,
  // measured with the camera before the fit and the window's pixels): in
  // the Docked layout's smaller view, a plane drawn 80 px about the origin
  // at the frame's edge fitted 15 % wider than the same plane at 100 mm.
  // Hidden (with their highlights)
  // until the fit is made, and their points added here instead.
  std::vector<occ::handle<PrsMgr_Presentation>> screenSized;
  std::vector<gp_Pnt> screenAnchors;
  if (!m_screenDatums.isEmpty()) {
    for (const auto* objects : {&m_datums, &m_highlights}) {
      for (const occ::handle<AIS_Shape>& object : *objects) {
        if (object.IsNull() || object->TransformPersistence().IsNull()) {
          continue;
        }
        const auto info = m_pickInfo.find(object.get());
        if (info == m_pickInfo.end()) {
          continue;
        }
        const std::optional<gp_Pnt> anchor = screenDatumAnchor(info->second.item);
        if (!anchor) {
          continue;
        }
        bool shown = false;
        for (const occ::handle<PrsMgr_Presentation>& presentation : object->Presentations()) {
          if (!presentation.IsNull() && presentation->IsDisplayed()) {
            presentation->SetVisible(false);
            screenSized.push_back(presentation);
            shown = true;
          }
        }
        if (shown) {
          screenAnchors.push_back(*anchor);
        }
      }
    }
  }
  const auto restoreScreenSized = qScopeGuard([&] {
    for (const occ::handle<PrsMgr_Presentation>& presentation : screenSized) {
      presentation->SetVisible(true);
    }
  });
  // What FitAll fits: the shown objects, without the orientation cube and
  // the Layout Grid.
  m_viewStep = "the shown objects' box";
  if (m_sketchBatches) {
    m_sketchBatches->update(); // the sketches' lines in the box (mitcad#5257)
  }
  Bnd_Box box = shownObjectsBox(m_view, m_grid);
  for (const gp_Pnt& anchor : screenAnchors) {
    box.Add(anchor);
  }
  if (box.IsVoid()) {
    // Nothing to fit: an empty design, whose origin is hidden. OCCT's fit
    // would keep the camera as it was (the previous design's or the
    // start's), and the fit into the free area zoomed it out further on
    // each Fit (mitcad#1000); the origin is framed instead.
    frameOrigin(fitted);
    return;
  }
  if (box.IsWhole()) {
    return;
  }
  // OCCT leaves out boxes beyond float range, not those that are no number
  // (an object at a place that is none): the camera would become none too
  // (mitcad#773), so the turn keeps the camera's size and place then.
  double x0 = 0.0;
  double y0 = 0.0;
  double z0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;
  double z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  if (!isFinite(gp_XYZ(x0, y0, z0)) || !isFinite(gp_XYZ(x1, y1, z1))) {
    qWarning().noquote() << "View fit left out: the shown objects' box is not finite";
    return;
  }
  m_viewStep = "the fit";
  if (!m_view->FitMinMax(fitted, box, 0.15, 10.0 * Precision::Confusion())) {
    // A box with no size (a point shown at the origin): framed as nothing.
    frameOrigin(fitted);
    return;
  }
  m_viewStep = "the fit to the free area";
  keepEyeOffCentre(*fitted);
  fitToFreeArea(fitted);
}

void OcctViewer::frameOrigin(const occ::handle<Graphic3d_Camera>& camera) const {
  if (m_originBox.IsVoid()) {
    return; // no origin known: the camera stays as it is
  }
  m_viewStep = "the origin's framing";
  // Fitted as in a view at least as wide as tall: the visible height then
  // depends only on the box and the direction, not on the view's size, and
  // a view that is narrow for a moment (a window being maximized) frames it
  // as the wide view it becomes.
  const double aspect = camera->Aspect();
  occ::handle<Graphic3d_Camera> wide = new Graphic3d_Camera();
  wide->Copy(camera);
  wide->SetAspect(std::max(1.0, aspect));
  if (!wide->FitMinMax(m_originBox, 10.0 * Precision::Confusion(), false)) {
    return;
  }
  const double height = wide->ViewDimensions().Y() / kOriginShare;
  camera->Copy(wide);
  camera->SetAspect(aspect);
  setVisibleHeight(*camera, height);
  // In the middle of the cards' free area, without the zoom out of a fit
  // into it (that depends on the cards' share of the view).
  m_viewStep = "the origin's move to the free area";
  const gp_Vec move = freeAreaShift(camera);
  camera->SetEyeAndCenter(camera->Eye().Translated(move), camera->Center().Translated(move));
}

QRectF OcctViewer::freeArea() const {
  // The cards are strips at the sides or along the bottom (the timeline,
  // as wide as the view): each takes the whole strip of the view it
  // reaches into, from its edge, so that the free area stays a rectangle.
  const QRectF whole(0.0, 0.0, width(), height());
  qreal left = 0.0;
  qreal right = whole.right();
  qreal top = m_topCardsBottom; // below the rows of cards at the top (mitcad#425)
  qreal bottom = whole.bottom();
  for (const QRect& card : m_covered) {
    // A small card in the view's lower half that reaches neither side (the
    // navigation bar at the bottom centre, mitcad#1086; the side cards
    // start at the window's margin) is a strip along the bottom too, not
    // one at a side.
    const int sideReach = 2 * 12;
    const bool acrossBottom =
        card.left() > sideReach && card.right() < width() - sideReach && card.top() > height() / 2;
    if (card.width() > 0.6 * width() || acrossBottom) {
      if (card.center().y() > height() / 2) {
        bottom = std::min<qreal>(bottom, card.top());
      } else {
        top = std::max<qreal>(top, card.bottom() + 1);
      }
    } else if (card.center().x() < width() / 2) {
      left = std::max<qreal>(left, card.right() + 1);
    } else {
      right = std::min<qreal>(right, card.left());
    }
  }
  const QRectF free(QPointF(left, top), QPointF(right, bottom));
  // A view that is nearly all covered keeps the whole view.
  return free.width() < 0.3 * width() || free.height() < 0.3 * height() ? whole : free;
}

void OcctViewer::fitToFreeArea(const occ::handle<Graphic3d_Camera>& camera) const {
  // The rows at the top (the Floating layout's toolbar) count alone too: a
  // fit with no card at a side or the bottom put the model under them
  // (mitcad#2684, GitHub mitcad/Mitcad#794).
  if ((m_covered.empty() && m_topCardsBottom <= 0) || width() <= 0 || height() <= 0) {
    return;
  }
  fitToArea(camera, freeArea());
}

void OcctViewer::fitToArea(const occ::handle<Graphic3d_Camera>& camera, const QRectF& area) const {
  if (width() <= 0 || height() <= 0 || area.isEmpty()) {
    return;
  }
  const qreal zoomOut = std::max(width() / area.width(), height() / area.height());
  if (camera->IsOrthographic()) {
    camera->SetScale(camera->Scale() * zoomOut);
  } else {
    camera->SetDistance(camera->Distance() * zoomOut);
  }
  const gp_Vec move = areaShift(camera, area);
  camera->SetEyeAndCenter(camera->Eye().Translated(move), camera->Center().Translated(move));
}

gp_Vec OcctViewer::freeAreaShift(const occ::handle<Graphic3d_Camera>& camera) const {
  return areaShift(camera, freeArea());
}

gp_Vec OcctViewer::areaShift(const occ::handle<Graphic3d_Camera>& camera, const QRectF& area) const {
  if (width() <= 0 || height() <= 0) {
    return gp_Vec(0.0, 0.0, 0.0);
  }
  // The model sits in the middle of the view; the middle of the area is
  // dx, dy pixels from there. Moving the camera the other way moves the
  // model there.
  const QPointF shift = area.center() - QPointF(width() / 2.0, height() / 2.0);
  const gp_XYZ extent = camera->ViewDimensions(camera->Distance());
  const double perPixel = extent.Y() / height();
  const std::optional<gp_Dir> right = crossedDir(camera->Direction(), camera->Up());
  if (!right) {
    return gp_Vec(0.0, 0.0, 0.0); // no screen axes to pan along (mitcad#773)
  }
  return (gp_Vec(*right) * shift.x() - gp_Vec(camera->Up()) * shift.y()) * -perPixel;
}

void OcctViewer::moveCamera(const occ::handle<Graphic3d_Camera>& end) {
  // A camera command (a standard view, Home, the cube, Look At, a sketch's
  // view) ends View › Turntable (mitcad#3249).
  stopTurntable(QStringLiteral("a camera move"));
  // A glide into a sketch still on its way is taken over (mitcad#4293).
  finishSketchGlide(QStringLiteral("taken over by another camera move"));
  AbortViewAnimation();
  // Where it ends, in the projection Perspective with Orthographic Faces
  // gives it (mitcad#2473); an animation's start follows in its frames.
  followFaces(*end);
  // A window nobody sees moves at once: one not exposed (Windows session 0,
  // where Qt never exposes it) draws no steady frames, so a glide stayed at
  // its start until something else drew one, and the datums' places waited
  // for its rest (mitcad#2248: Create Sketch's move clear of the cards).
  const QWindow* handle = window()->windowHandle();
  const bool unseen = handle == nullptr || !handle->isExposed();
  if (!m_navigation.animate || m_view->Window().IsNull() || !isVisible() || unseen) {
    m_view->Camera()->Copy(end);
    m_view->Invalidate();
    cameraMoved();
    // Smooth view transitions off (mitcad#5989) move a shown view at once
    // too: also a navigation then, or a fit under a command's input left
    // its pick places and markers where they were before the move.
    const bool jumpNavigates = m_navigation.animate ? unseen : (isVisible() && !m_view->Window().IsNull());
    if (jumpNavigates) {
      // Still a navigation, as the glide would have been: it ends after the
      // quiet time (navigationFinished), and what follows the end (the
      // command input's pick places) is logged again.
      navigationStep();
      updateNavigation();
    }
    requestFrame();
    return;
  }
  occ::handle<Graphic3d_Camera> start = new Graphic3d_Camera();
  start->Copy(m_view->Camera());
  const occ::handle<AIS_AnimationCamera>& animation = ViewAnimation();
  animation->SetView(m_view);
  animation->SetCameraStart(start);
  animation->SetCameraEnd(end);
  animation->SetOwnDuration(0.4);
  animation->StartTimer(0.0, 1.0, true, false);
  requestFrame();
}

void OcctViewer::turnTo(const gp_Dir& direction, const gp_Dir& up) {
  runViewOperation(QStringLiteral("turn"), [this, &direction, &up] { turnCameraTo(direction, up, false); });
}

void OcctViewer::turnToFace(const gp_Dir& direction, const gp_Dir& up) {
  const bool keepZoom = m_navigation.keepZoomOnFaces;
  runViewOperation(QStringLiteral("turn"),
                   [this, &direction, &up, keepZoom] { turnCameraTo(direction, up, keepZoom); });
}

void OcctViewer::turnCameraTo(const gp_Dir& direction, const gp_Dir& up, bool keepZoom) {
  if (!isFinite(direction.XYZ())) {
    qWarning().noquote() << "View turn left out: the direction is not finite";
    return;
  }
  m_viewStep = "the turned camera";
  occ::handle<Graphic3d_Camera> end = new Graphic3d_Camera();
  end->Copy(m_view->Camera());
  aimCamera(*end, direction, up, keepZoom);
  if (keepZoom) {
    // Keep zoom on cube turns and face views (mitcad#2684): no fit; the
    // projection Perspective with Orthographic Faces gives the end
    // (moveCamera) keeps the height too.
    qDebug().noquote() << QStringLiteral("View turn keeps the zoom");
  } else {
    fitCamera(end);
  }
  m_viewStep = "the camera's move";
  moveCamera(end);
}

bool OcctViewer::fitCubeTurn(const occ::handle<Graphic3d_Camera>& end) const {
  if (m_navigation.keepZoomOnFaces) {
    // Keep zoom on cube turns and face views: a face's, an edge's and a
    // corner's turn alike (mitcad#3096; faces alone in mitcad#2684). The
    // end's projection (Perspective with Orthographic Faces) follows the
    // direction at the same height (followFacesInView).
    // AIS_ViewCube turned its copy of the view's camera about the origin,
    // which moves a perspective eye nearer or farther: the view's camera is
    // turned about its own target instead, to the direction and up the
    // cube chose.
    const gp_Dir direction = end->Direction();
    const gp_Dir up = end->Up();
    end->Copy(m_view->Camera());
    aimCamera(*end, direction, up, true);
    qDebug().noquote() << QStringLiteral("View turn keeps the zoom");
    return true;
  }
  // What AIS_ViewCube fits (AIS_ViewCube::viewFitAll): the selection's box
  // when it fits the selection and there is one, else the shown objects'.
  m_viewStep = "the cube turn's box";
  Bnd_Box box;
  if (m_orientationCube->ToFitSelected()) {
    box = m_context->BoundingBoxOfSelection(m_view);
  }
  if (box.IsVoid()) {
    if (m_sketchBatches) {
      m_sketchBatches->update(); // the sketches' lines in the box (mitcad#5257)
    }
    box = shownObjectsBox(m_view, m_grid); // as fitCamera (mitcad#4768)
  }
  if (box.IsVoid() || box.IsWhole()) {
    return true; // nothing to fit: the camera stays as turned, as in AIS_ViewCube
  }
  double x0 = 0.0;
  double y0 = 0.0;
  double z0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;
  double z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  if (!isFinite(gp_XYZ(x0, y0, z0)) || !isFinite(gp_XYZ(x1, y1, z1))) {
    qWarning().noquote() << "View fit left out: the shown objects' box is not finite";
    return true; // as fitCamera (mitcad#773)
  }
  // Fitted in the projection it ends in (as fitCamera), with AIS_ViewCube's
  // margin, then into the part of the view the panels leave free: the
  // Floating layout's toolbar rows and cards (mitcad#2684).
  m_viewStep = "the cube turn's fit";
  followFaces(*end);
  if (!m_view->FitMinMax(end, box, 0.01, 10.0 * Precision::Confusion())) {
    return true;
  }
  keepEyeOffCentre(*end);
  m_viewStep = "the cube turn's fit to the free area";
  fitToFreeArea(end);
  return true;
}

QRectF OcctViewer::fittedScreenBox() const {
  const Bnd_Box box = m_view->View()->MinMaxValues();
  if (box.IsVoid() || box.IsWhole()) {
    return {};
  }
  return screenBox(box);
}

void OcctViewer::goHome() {
  if (m_home) {
    setCamera(*m_home);
    return;
  }
  // From the front right and above, a few degrees off the isometric view
  // so that the origin planes' edges do not lie on top of each other
  // (mitcad#1698, view/DefaultView.hpp); View › Isometric stays exact.
  turnTo(defaultViewDirection(), defaultViewUp());
}

bool OcctViewer::openAtHome() {
  if (!m_home) {
    return false;
  }
  const CameraState home = *m_home;
  if (!placeCamera(home, false)) {
    return false;
  }
  // The saved camera wins over the framing the open asked for before
  // (a new design's at the start, the last design's fit) and over the fit
  // of the design's first bodies, also when they come into the view later.
  m_fitPending = false;
  m_framingNewDesign = false;
  m_firstFit.disarm();
  // A framing made: the view's first window keeps the height it shows
  // (attachView), instead of the empty scene's 250 mm.
  m_fitMade = true;
  qInfo().noquote() << QStringLiteral("View: opened at the design's home view");
  return true;
}

bool OcctViewer::runViewOperation(const QString& operation, const std::function<void()>& run) {
  // A camera command ends View › Turntable before it moves the camera
  // (mitcad#3249).
  stopTurntable(QStringLiteral("the view's %1").arg(operation));
  occ::handle<Graphic3d_Camera> before = new Graphic3d_Camera();
  before->Copy(m_view->Camera());
  const char* outerStep = m_viewStep;
  m_viewStep = nullptr;
  QString failure;
  try {
    run();
  } catch (const Standard_Failure& error) {
    failure = QStringLiteral("%1: %2").arg(QString::fromLatin1(typeid(error).name()),
                                           QString::fromUtf8(error.what()));
  } catch (const std::exception& error) {
    failure = QStringLiteral("%1: %2").arg(QString::fromLatin1(typeid(error).name()), QString::fromUtf8(error.what()));
  } catch (...) {
    failure = QStringLiteral("an exception of an unknown type");
  }
  const char* step = m_viewStep;
  m_viewStep = outerStep;
  if (failure.isEmpty()) {
    return true;
  }
  // "View operation failed: turn (the fit to the free area):
  // Standard_ConstructionError: …", for UI tests and reports (mitcad#773).
  qWarning().noquote() << QStringLiteral("View operation failed: %1%2: %3")
                              .arg(operation,
                                   step != nullptr ? QStringLiteral(" (%1)").arg(QString::fromLatin1(step)) : QString(),
                                   failure);
  AbortViewAnimation();
  m_view->Camera()->Copy(before);
  m_view->Invalidate();
  cameraMoved();
  requestFrame();
  return false;
}

// ---------------------------------------------------------------------------
// The orientation cube and the camera's log

// Empty while the cube is hidden (mitcad#5428): nothing keeps clear of it.
QRectF OcctViewer::cubeArea() const { return m_cubeShown ? QRectF(cubeSquare()) : QRectF(); }

bool OcctViewer::isCubeScale(int percent) {
  return percent == 75 || percent == 100 || percent == 125 || percent == 150;
}

int OcctViewer::cubeScaled(int length) const {
  // Half away from zero, the same on every compiler and Qt version.
  const int product = length * m_cubeScale;
  return (product + (product >= 0 ? 50 : -50)) / 100;
}

int OcctViewer::cubeScaledSize(int length) const { return length * m_cubeScale / 100; }

void OcctViewer::setCubeScale(int percent) {
  if (!isCubeScale(percent)) {
    percent = 100;
  }
  if (percent == m_cubeScale) {
    return;
  }
  m_cubeScale = percent;
  qDebug().noquote() << QStringLiteral("Orientation cube size %1 %").arg(percent);
  applyCubePlacement();
  sizeCubeButtons();
  placeHomeButton();
  placeCubeArrows();
  m_loggedCamera.clear(); // the cube's places moved
  m_restTimer->start();
  emit cubeAreaChanged();
  emit overlayInsetsChanged(); // the watermark and the sketch overlay follow
}

void OcctViewer::setCubeLabelHeight(int percent) {
  if (!isCubeLabelHeight(percent)) {
    percent = 100;
  }
  if (percent == m_cubeLabelHeight) {
    return;
  }
  m_cubeLabelHeight = percent;
  qDebug().noquote() << QStringLiteral("Orientation cube label height %1 %").arg(percent);
  if (setViewCubeLabelHeight(*m_orientationCube, percent)) {
    m_context->Redisplay(m_orientationCube, false); // the faces' textures anew
    sceneChanged();
  }
}

void OcctViewer::setCubeStyle(CubeStyle style) {
  if (style == m_cubeStyle) {
    return;
  }
  m_cubeStyle = style;
  qDebug().noquote() << QStringLiteral("Orientation cube style %1").arg(cubeStyleId(style));
  if (setViewCubeStyle(*m_orientationCube, style)) {
    m_context->Redisplay(m_orientationCube, false); // the faces and bevels anew (mitcad#4774)
    sceneChanged();
  }
}

bool OcctViewer::setCubeBody(const TopoDS_Shape& shape, const gp_Trsf& placement, const CubeBodyColors& colors) {
  if (shape.IsNull()) {
    return false;
  }
  if (!m_cubeBodyShape.IsNull() && shape.IsEqual(m_cubeBodyShape) &&
      sameCubeBodyTurn(placement, m_cubeBodyPlacement)) {
    drawCubeBody(m_cubeBodyMesh, colors); // other colours at most
    return true;
  }
  // Turned into the design's axes as its occurrence places it (mitcad#5886).
  auto mesh = std::make_shared<CubeBodyMesh>(cubeBodyMesh(shape, placement));
  if (mesh->empty()) {
    return false;
  }
  m_cubeBodyShape = shape;
  m_cubeBodyPlacement = placement;
  drawCubeBody(std::move(mesh), colors);
  return true;
}

void OcctViewer::showCubeBody(std::shared_ptr<const CubeBodyMesh> mesh, const CubeBodyColors& colors) {
  if (mesh != m_cubeBodyMesh) {
    m_cubeBodyShape.Nullify();
    m_cubeBodyPlacement = gp_Trsf();
  }
  drawCubeBody(std::move(mesh), colors);
}

void OcctViewer::drawCubeBody(std::shared_ptr<const CubeBodyMesh> mesh, const CubeBodyColors& colors) {
  const bool meshChanged = mesh != m_cubeBodyMesh;
  const bool colorsChanged = mesh != nullptr && colors != m_cubeBodyColors;
  if (!meshChanged && !colorsChanged) {
    return;
  }
  m_cubeBodyMesh = std::move(mesh);
  m_cubeBodyColors = m_cubeBodyMesh ? colors : CubeBodyColors();
  setViewCubeBody(*m_orientationCube, m_cubeBodyMesh, m_cubeBodyColors);
  if (meshChanged && m_cubeBodyMesh) {
    qDebug().noquote() << QStringLiteral("Orientation cube body: %1 triangles, %2 directions")
                              .arg(m_cubeBodyMesh->triangles.size())
                              .arg(m_cubeBodyMesh->targetCount());
    // How it lies in the design's axes (mitcad#5886: a body of a turned
    // component lies as the design shows it, not as its component's axes).
    const gp_XYZ reach = m_cubeBodyMesh->halfExtent();
    qDebug().noquote() << QStringLiteral("Orientation cube body extent: x %1, y %2, z %3")
                              .arg(reach.X(), 0, 'f', 2)
                              .arg(reach.Y(), 0, 'f', 2)
                              .arg(reach.Z(), 0, 'f', 2);
  } else if (meshChanged) {
    qDebug().noquote() << "Orientation cube body: none (the cube)";
  }
  // The colours drawn (mitcad#6379), told when they or their number change.
  const int distinct = viewCubeBodyColorCount(*m_orientationCube);
  if (m_cubeBodyMesh && (colorsChanged || distinct != m_cubeBodyColorsLogged)) {
    qDebug().noquote() << QStringLiteral("Orientation cube body colours: %1").arg(distinct);
  }
  m_cubeBodyColorsLogged = distinct;
  if (m_context->IsDisplayed(m_orientationCube)) {
    if (meshChanged) {
      m_context->ClearDetected(false); // the old parts' hover
      m_cubeHoverLogged = -1;
      m_context->Redisplay(m_orientationCube, false);
      m_context->RecomputeSelectionOnly(m_orientationCube); // picked as drawn
    } else {
      m_context->RecomputePrsOnly(m_orientationCube, false); // the same parts pick and hover
    }
  }
  sceneChanged();
  if (meshChanged && qEnvironmentVariableIsSet("MITCAD_LOG_ORIENTATION_CUBE") && m_cubeShown &&
      !m_view->Window().IsNull() && isVisible()) {
    logOrientationCube(); // where each part of the body picks now
  }
}

bool OcctViewer::cubeShowsBody() const { return viewCubeShowsBody(*m_orientationCube); }

void OcctViewer::sizeCubeButtons() {
  // At 100 %: the home button 36 x 24 with a 14 pixel icon, the arrows
  // 26 x 26 with 12 pixel icons in the cube's glass (Floating), 22 x 22
  // with 16 pixel icons Docked.
  const bool glass = chromeStyle() == ChromeStyle::Floating;
  m_homeButton->setIconSize(QSize(cubeScaledSize(14), cubeScaledSize(14)));
  m_homeButton->setFixedSize(QSize(cubeScaledSize(36), cubeScaledSize(24)));
  // The handle that moves the corner (mitcad#3347): a smaller capsule of the
  // same glass.
  m_cubeHandle->setIconSize(QSize(cubeScaledSize(14), cubeScaledSize(14)));
  m_cubeHandle->setFixedSize(QSize(cubeScaledSize(30), cubeScaledSize(20)));
  const int arrow = cubeScaledSize(glass ? 26 : 22);
  const int icon = cubeScaledSize(glass ? 12 : 16);
  for (const auto& [id, button] : m_cubeArrows) {
    (void)id;
    button->setIconSize(QSize(icon, icon));
    button->setFixedSize(QSize(arrow, arrow));
  }
  sizeCubeNavigate(); // the Pan and Zoom controls (mitcad#3794)
}

void OcctViewer::logCubeCorner() {
  // "Orientation cube corner 150 %: area 285, offset 150, cube 105.0 px,
  // font 16.8 px; home 54x36 icon 21 at -110,-137; arrows 39x39 icon 18,
  // up 0,-102 down 0,102 ...; closest 0 px apart" (mitcad#2071, for UI
  // tests): the cube's size and font in widget pixels, the home button's
  // upper left and the arrows' middles from the cube's middle, and how far
  // apart the nearest two of the home button and the arrows are (below 0:
  // they overlap).
  const QPoint middle = cubeMiddle();
  std::vector<QRect> buttons{m_homeButton->geometry()};
  QStringList arrows;
  for (const auto& [id, arrow] : m_cubeArrows) {
    const QPoint at = arrow->pos() + QPoint(arrow->width() / 2, arrow->height() / 2) - middle; // as placed
    arrows << QStringLiteral("%1 %2,%3").arg(id).arg(at.x()).arg(at.y());
    buttons.push_back(arrow->geometry());
  }
  int closest = std::numeric_limits<int>::max();
  for (std::size_t i = 0; i < buttons.size(); ++i) {
    for (std::size_t j = i + 1; j < buttons.size(); ++j) {
      const QRect& a = buttons[i];
      const QRect& b = buttons[j];
      const int apartX = std::max(a.left(), b.left()) - std::min(a.right(), b.right()) - 1;
      const int apartY = std::max(a.top(), b.top()) - std::min(a.bottom(), b.bottom()) - 1;
      closest = std::min(closest, std::max(apartX, apartY));
    }
  }
  const QSize arrowSize = m_cubeArrows.empty() ? QSize() : m_cubeArrows.front().second->size();
  const QSize arrowIcon = m_cubeArrows.empty() ? QSize() : m_cubeArrows.front().second->iconSize();
  const QPoint home = m_homeButton->pos() - middle;
  const QString line =
      QStringLiteral("%1 %: area %2, offset %3, cube %4 px, font %5 px; home %6x%7 icon %8 at %9,%10; "
                     "arrows %11x%12 icon %13, %14; closest %15 px apart")
          .arg(m_cubeScale)
          .arg(cubeAreaSize())
          .arg(cubeOffset())
          .arg(m_cubeBaseSize * m_cubeScale / 100.0, 0, 'f', 1)
          .arg(m_cubeBaseFont * m_cubeScale / 100.0, 0, 'f', 1)
          .arg(m_homeButton->width())
          .arg(m_homeButton->height())
          .arg(m_homeButton->iconSize().width())
          .arg(home.x())
          .arg(home.y())
          .arg(arrowSize.width())
          .arg(arrowSize.height())
          .arg(arrowIcon.width())
          .arg(arrows.join(QLatin1Char(' ')))
          .arg(closest);
  if (line != m_loggedCubeCorner) {
    m_loggedCubeCorner = line;
    qDebug().noquote() << QStringLiteral("Orientation cube corner %1").arg(line);
  }
}

void OcctViewer::updateOverlayIcons() {
  const IconBackdrop backdrop = m_backgroundDark ? IconBackdrop::Dark : IconBackdrop::Light;
  m_homeButton->setIcon(overlayIcon(QStringLiteral("home"), backdrop));
  m_cubeHandle->setIcon(overlayIcon(QStringLiteral("grip"), backdrop));
  for (const auto& [id, arrow] : m_cubeArrows) {
    arrow->setIcon(overlayIcon(id, backdrop));
  }
  m_cubePan->setIcon(overlayIcon(QStringLiteral("pan"), backdrop));
  m_cubeZoom->setIcon(overlayIcon(QStringLiteral("zoom"), backdrop));
}

void OcctViewer::applyDevicePixelRatio() {
  // Qt's widget coordinates (the cube's area, the buttons over it) are in
  // device independent pixels, but OCCT places and sizes the cube and picks
  // in device pixels: at 2x the cube would be half its size among the
  // buttons. The same ratio keeps the pick tolerance as near as it feels.
  const qreal ratio = devicePixelRatioF();
  if (ratio <= 0.0) {
    return;
  }
  // The selection's and the hover's lines too (mitcad#1803): as wide on a
  // 200 % display as on a 100 % one; and the sketches' curves (mitcad#2063).
  if (!qFuzzyCompare(ratio, m_highlightRatio)) {
    m_highlightRatio = ratio;
    restyleHighlights();
    restyleSketchLines();
    // The bodies' edges too where Body edge width is in logical pixels
    // (Medium and Thick, mitcad#3839); Thin stays one device pixel.
    if (m_bodyEdgeLook.width != BodyEdgeWidth::Thin && !m_bodies.empty()) {
      redrawBodies();
    }
  }
  if (qFuzzyCompare(ratio, m_cubeRatio)) {
    return;
  }
  m_cubeRatio = ratio;
  m_context->SetPixelTolerance(qRound(kPickTolerance * ratio));
  applyCubePlacement();
}

double OcctViewer::lineRatio() const {
  return m_highlightRatio > 0.0 ? m_highlightRatio : 1.0;
}

double OcctViewer::highlightEdgeWidth() const {
  return selectedEdgeWidth(m_selectionLook.width) * lineRatio();
}

double OcctViewer::highlightBoundaryWidth() const {
  return selectedBoundaryWidth(m_selectionLook.width) * lineRatio();
}

double OcctViewer::outlinePickWidth() const {
  return highlightEdgeWidth() + kOutlinePickExtraWidth * lineRatio();
}

double OcctViewer::hoverEdgeWidth() const {
  return m_edgesFirst ? outlinePickWidth() : highlightEdgeWidth();
}

void OcctViewer::setSelectionLook(const SelectionLook& look) {
  if (look == m_selectionLook) {
    return;
  }
  m_selectionLook = look;
  restyleHighlights();
}

void OcctViewer::setOwnSelectionStyle() {
  // OCCT's own selection is cleared as soon as it is made
  // (OnSelectionChanged); should it show, it looks as setHighlights' does:
  // its faces filled in Selected face color (mitcad#4295), lit without
  // shine (mitcad#5422).
  for (const Prs3d_TypeOfHighlight type :
       {Prs3d_TypeOfHighlight_Selected, Prs3d_TypeOfHighlight_LocalSelected}) {
    setHighlightStyle(m_context->HighlightStyle(type), occtColor(m_selectionLook.color),
                      occtColor(m_selectionLook.faceFill()),
                      litFillMaterial(kSelectedTransparency, m_selectionFillReflectance), highlightEdgeWidth(),
                      highlightBoundaryWidth());
  }
}

void OcctViewer::restyleHighlights() {
  setOwnSelectionStyle();
  applyHoverColor(m_hoverColor); // the hover's styles at the new widths
  // The highlights shown drawn again at the new widths; their colours are
  // the caller's (MainWindow::applySelectionLook).
  if (!m_shownHighlights.empty()) {
    setHighlights(m_shownHighlights);
  }
  logSelectionLook();
  logProjectedCurves(); // the highlight over a projected curve (mitcad#4536)
}

void OcctViewer::logSelectionLook() {
  // The faces' fill last (mitcad#4295): "...; faces #806000" or "...;
  // faces = selection" (Selected face color, OCCT's own selection's fill
  // read back).
  const occ::handle<Prs3d_Drawer>& own = m_context->HighlightStyle(Prs3d_TypeOfHighlight_Selected);
  const QString ownFill = own->BasicFillAreaAspect().IsNull()
                              ? QStringLiteral("none")
                              : qtColor(own->BasicFillAreaAspect()->InteriorColor()).name();
  const QString look = QStringLiteral("%1; edges %2 px (%3 x ratio %4), face boundaries %5 px, plain edges %6 px; "
                                      "%7 (own selection fill %8)")
                           .arg(m_selectionLook.describe())
                           .arg(highlightEdgeWidth())
                           .arg(selectedEdgeWidth(m_selectionLook.width))
                           .arg(m_highlightRatio)
                           .arg(highlightBoundaryWidth())
                           .arg(kPlainEdgeWidth)
                           .arg(m_selectionLook.describeFaces(), ownFill);
  if (look != m_loggedSelectionLook) {
    m_loggedSelectionLook = look;
    qDebug().noquote() << QStringLiteral("View selection look: %1").arg(look);
  }
}

void OcctViewer::noteHighlightLine(SelectKind kind, const occ::handle<AIS_Shape>& object) {
  // What OCCT draws the line with, not what was asked for.
  const occ::handle<Prs3d_LineAspect>& line = object->Attributes()->WireAspect();
  if (line.IsNull()) {
    return;
  }
  const double drawnWidth = line->Aspect()->Width();
  m_drawnHighlightLine = QStringLiteral("%1 %2 px (%3 x ratio %4), color %5; plain edges %6 px")
                             .arg(SelectionItem::kindName(kind))
                             .arg(drawnWidth)
                             .arg(selectedEdgeWidth(m_selectionLook.width))
                             .arg(m_highlightRatio)
                             .arg(qtColor(line->Aspect()->Color()).name())
                             .arg(kPlainEdgeWidth);
}

void OcctViewer::noteHighlightFill(SelectKind kind, const Quantity_Color& fill,
                                   const std::optional<Quantity_Color>& boundary) {
  // What the aspects hold, read back from them (mitcad#4295).
  m_drawnHighlightFill = QStringLiteral("%1 %2, boundaries %3")
                             .arg(SelectionItem::kindName(kind), qtColor(fill).name(),
                                  boundary ? qtColor(*boundary).name() : QStringLiteral("none"));
}

void OcctViewer::applyCubePlacement() {
  const bool displayed = m_context->IsDisplayed(m_orientationCube);
  if (displayed) {
    m_context->Remove(m_orientationCube, false);
  }
  // The face and the wider bevels for the size (mitcad#1620).
  // At the cube's size (mitcad#2071) on top of the device pixel ratio.
  const double scale = m_cubeRatio * m_cubeScale / 100.0;
  sizeViewCube(*m_orientationCube, m_cubeBaseSize * scale);
  m_orientationCube->SetFontHeight(m_cubeBaseFont * scale);
  applyCubePersistence();
  if (displayed) {
    m_context->Display(m_orientationCube, 0, 0, false);
  }
  sceneChanged();
}

void OcctViewer::applyCubePersistence() {
  // From the anchor corner OCCT keeps it at (mitcad#3347): at the default
  // place the upper right, its middle cubeOffset plus the cube insets in
  // from the right and the top, as before.
  const QPoint middle = cubeMiddle();
  const CubeAnchor anchor = cubePersistenceAnchor();
  const bool left = anchor == CubeAnchor::TopLeft || anchor == CubeAnchor::BottomLeft;
  const bool top = anchor == CubeAnchor::TopLeft || anchor == CubeAnchor::TopRight;
  const Aspect_TypeOfTriedronPosition corner = top ? (left ? Aspect_TOTP_LEFT_UPPER : Aspect_TOTP_RIGHT_UPPER)
                                                   : (left ? Aspect_TOTP_LEFT_LOWER : Aspect_TOTP_RIGHT_LOWER);
  const QPoint offset(left ? middle.x() : width() - middle.x(), top ? middle.y() : height() - middle.y());
  m_orientationCube->SetTransformPersistence(cubePersistence(m_cubeRatio, corner, offset));
  logCubeAxes(); // the letters moved with the corner (mitcad#5669)
}

void OcctViewer::setCoveredRects(const std::vector<QRect>& rects) {
  if (rects == m_covered) {
    return;
  }
  m_covered = rects;
  logCubeAxes(); // the cards against the axis triad's letters (mitcad#5669)
  emit coveredChanged();
}

void OcctViewer::setTopCards(const std::vector<QRect>& cards, int bottom) {
  m_topCards = cards;
  m_topCardsBottom = std::max(0, bottom);
}

void OcctViewer::setCardSlots(const std::vector<QRect>& cards) {
  if (cards == m_cardSlots) {
    return;
  }
  m_cardSlots = cards;
  emit coveredChanged();
}

bool OcctViewer::isCovered(const QPointF& position) const {
  // The top cards exactly: the gaps between them are narrower than the margin.
  if (std::any_of(m_topCards.begin(), m_topCards.end(),
                  [&position](const QRect& rect) { return QRectF(rect).contains(position); })) {
    return true;
  }
  if (std::any_of(m_handleBoxes.begin(), m_handleBoxes.end(),
                  [&position](const QRect& rect) { return QRectF(rect).adjusted(-3, -3, 3, 3).contains(position); })) {
    return true;
  }
  // The orientation cube's move handle (mitcad#3347): hidden until the
  // pointer is over the cube's square, it then shows under a pointer
  // inside it and takes the press, so a point there picks nothing in the
  // view, though the hidden handle lets a pick test reach the face behind
  // it (the UI tests' pick places).
  if (m_cubeShown && m_cubeHandle != nullptr &&
      QRectF(m_cubeHandle->geometry()).adjusted(-3, -3, 3, 3).contains(position) &&
      (m_cubeHandle->isVisible() || (!m_nativeControls && QRectF(cubeSquare()).contains(position)))) {
    return true;
  }
  // The cube's Pan and Zoom controls (mitcad#3794) take a press on them.
  for (const QWidget* control : {static_cast<QWidget*>(m_cubePan), static_cast<QWidget*>(m_cubeZoom)}) {
    if (control != nullptr && control->isVisible() && QRectF(control->geometry()).contains(position)) {
      return true;
    }
  }
  // The cube's arrows (shown while the view looks straight at a face) and
  // its Home button take a press on them too: a pick place under one
  // turned or rolled the view instead (mitcad#5209: the end of a wall's top
  // plate under the roll arrow, seen from the right).
  if (m_homeButton != nullptr && m_homeButton->isVisible() && QRectF(m_homeButton->geometry()).contains(position)) {
    return true;
  }
  if (std::any_of(m_cubeArrows.begin(), m_cubeArrows.end(), [&position](const auto& arrow) {
        return arrow.second->isVisible() && QRectF(arrow.second->geometry()).contains(position);
      })) {
    return true;
  }
  // Measure's callouts in the view take a press (a drag, Copy): a point
  // there picks nothing (0.84.0-rc1: a pick place under the first pick's
  // callout).
  if (m_measureReadoutOverlay != nullptr && m_measureReadoutOverlay->takesPress(position)) {
    return true;
  }
  // The handles of a command, where a press stays with them (mitcad#1105).
  if (!m_handleAreasOwner.isNull() &&
      std::any_of(m_handleAreas.begin(), m_handleAreas.end(), [&position](const HandleArea& area) {
        return distanceToLine(position, area.line) < area.reach;
      })) {
    return true;
  }
  return std::any_of(m_covered.begin(), m_covered.end(), [&position](const QRect& rect) {
    return QRectF(rect).adjusted(-6, -6, 6, 6).contains(position);
  });
}

void OcctViewer::setBadgeWidth(int width) {
  if (width != m_badgeWidth) {
    m_badgeWidth = width;
    emit badgeWidthChanged();
  }
}

void OcctViewer::setOverlayInsets(const QMargins& insets, const QMargins& cube) {
  if (insets == m_overlayInsets && cube == m_cubeInsets) {
    return;
  }
  m_overlayInsets = insets;
  m_cubeInsets = cube;
  QString line = QStringLiteral("View overlay insets %1 %2 %3 %4")
                     .arg(insets.left())
                     .arg(insets.top())
                     .arg(insets.right())
                     .arg(insets.bottom());
  if (cube.top() != insets.top() || cube.right() != insets.right()) {
    line += QStringLiteral(", cube %1 %2").arg(cube.top()).arg(cube.right()); // nested (mitcad#2872)
  }
  qDebug().noquote() << line;
  applyCubePlacement();
  placeHomeButton();
  placeCubeArrows();
  for (QWidget* overlay : findChildren<QWidget*>(Qt::FindDirectChildrenOnly)) {
    overlay->update(); // the sketch overlay's badge
  }
  m_loggedCamera.clear(); // the cube's places moved
  m_restTimer->start();
  emit overlayInsetsChanged();
}

void OcctViewer::placeHomeButton() {
  // Hidden with the cube (mitcad#5428): no Tab stop either.
  if (m_nativeControls || !m_cubeShown) {
    m_homeButton->hide();
    return;
  }
  m_homeButton->show();
  // At the cube's upper left, at the cube's size (mitcad#2071), wherever
  // the corner is (mitcad#3347).
  const QPoint middle = cubeMiddle();
  m_homeButton->move(middle.x() - cubeScaled(73), middle.y() - cubeOffset() + cubeScaled(9));
  m_homeButton->raise();
  if (m_cubeMove) {
    return; // logged where the corner is dropped
  }
  const QPoint at = mapTo(window(), m_homeButton->geometry().center());
  qDebug().noquote() << QStringLiteral("View home at %1,%2").arg(at.x()).arg(at.y());
}

void OcctViewer::placeCubeArrows() {
  // Around the cube's middle (cubeOffset from the corner), at the cube's
  // size (mitcad#2071), wherever the corner is (mitcad#3347).
  const QPoint middle = cubeMiddle();
  for (const auto& [id, arrow] : m_cubeArrows) {
    QPoint at(0, -70); // ccw
    if (id == QStringLiteral("up")) {
      at = QPoint(0, -68);
    } else if (id == QStringLiteral("down")) {
      at = QPoint(0, 68);
    } else if (id == QStringLiteral("left")) {
      at = QPoint(-68, 0);
    } else if (id == QStringLiteral("right")) {
      at = QPoint(68, 0);
    } else if (id == QStringLiteral("cw")) {
      at = QPoint(58, -58);
    } else {
      at.setX(32);
    }
    at = middle + QPoint(cubeScaled(at.x()), cubeScaled(at.y()));
    arrow->move(at - QPoint(arrow->width() / 2, arrow->height() / 2));
    arrow->raise();
  }
  publishCubeArrows();
  logCubeCorner();
  placeCubeHandle(); // and the place's line (mitcad#3347)
  placeCubeNavigate(); // the Pan and Zoom controls (mitcad#3794)
}

void OcctViewer::updateCubeArrows() {
  // Only while the view looks straight at a face.
  const gp_Dir direction = m_view->Camera()->Direction();
  const double along = std::max({std::abs(direction.X()), std::abs(direction.Y()), std::abs(direction.Z())});
  const bool faceOn = along > 1.0 - 1e-6;
  m_cubeFaceOn = faceOn;
  if (m_nativeControls) {
    for (const auto& arrow : m_cubeArrows) {
      arrow.second->hide();
    }
    publishCubeArrows();
    return;
  }
  // Not while the cube is hidden (mitcad#5428).
  const bool shown = faceOn && m_cubeShown;
  bool changed = false;
  for (const auto& [id, arrow] : m_cubeArrows) {
    changed = changed || arrow->isHidden() == shown;
    arrow->setVisible(shown);
  }
  if (shown) {
    for (const auto& [id, arrow] : m_cubeArrows) {
      const QPoint at = mapTo(window(), arrow->geometry().center());
      qDebug().noquote() << QStringLiteral("Orientation cube arrow %1 at %2,%3").arg(id).arg(at.x()).arg(at.y());
    }
  } else if (changed) {
    qDebug().noquote() << "Orientation cube arrows hidden";
  }
}

void OcctViewer::setNativeControls(bool native) {
  m_nativeControls = native;
  if (m_homeButton != nullptr) {
    m_homeButton->setVisible(!native && m_cubeShown);
  }
  // The Pan and Zoom controls (mitcad#3794): the Qt layout's only.
  if (native && m_cubeNavigate) {
    endCubeNavigate(true);
  }
  for (QWidget* control : {static_cast<QWidget*>(m_cubePan), static_cast<QWidget*>(m_cubeZoom)}) {
    if (control != nullptr) {
      control->setVisible(!native && m_cubeShown);
    }
  }
  for (const auto& arrow : m_cubeArrows) {
    if (native) {
      arrow.second->hide();
    }
  }
  publishCubeArrows();
}

void OcctViewer::publishCubeArrows() {
  // The hidden Qt arrows keep their places (placeCubeArrows): the native
  // ones take them, the same buttons in the same spots around the cube.
  std::vector<CubeArrow> arrows;
  if (m_nativeControls && m_cubeFaceOn && m_cubeShown) { // none with the cube hidden (mitcad#5428)
    for (const auto& [id, arrow] : m_cubeArrows) {
      arrows.push_back({id, arrow->toolTip(), overlaySymbol(id), arrow->geometry()});
    }
  }
  if (arrows != m_shownCubeArrows) {
    m_shownCubeArrows = std::move(arrows);
    emit cubeArrowsChanged();
  }
}

void OcctViewer::pressCubeArrow(const QString& id) {
  runViewOperation(QStringLiteral("cube arrow ") + id, [this, id] { turnCube(id); });
}

void OcctViewer::turnCube(const QString& arrow) {
  // The axes of the view (from the eye to the model, up, right), snapped
  // to the model's axes: the arrows show only while they are face on. The
  // up direction is snapped across the snapped direction, so that the three
  // stay square whatever the camera holds: snapped on their own, an up that
  // leaned towards the direction would become it, and their cross would
  // throw (mitcad#773). From where a glide still running goes, not from its
  // half-way camera: a second arrow within the glide turns on from the
  // first one's end (mitcad#2527).
  settleCamera();
  const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
  const gp_Dir direction = nearestAxis(camera->Direction().XYZ());
  const gp_Dir up = nearestAxis(upAcross(direction, camera->Up().XYZ()).XYZ());
  qDebug().noquote() << QStringLiteral("Orientation cube arrow %1").arg(arrow);
  const std::optional<gp_Dir> across = crossedDir(direction, up);
  if (!across) {
    return; // not expected: the two are square
  }
  const gp_Dir right = *across;
  if (arrow == QStringLiteral("up")) {
    turnTo(up.Reversed(), direction);
  } else if (arrow == QStringLiteral("down")) {
    turnTo(up, direction.Reversed());
  } else if (arrow == QStringLiteral("left")) {
    turnTo(right, up);
  } else if (arrow == QStringLiteral("right")) {
    turnTo(right.Reversed(), up);
  } else if (arrow == QStringLiteral("cw")) {
    turnTo(direction, right.Reversed());
  } else {
    turnTo(direction, right);
  }
}

bool OcctViewer::isOnOrientationCube(const QPointF& position) {
  if (m_view->Window().IsNull() || !cubeArea().contains(position)) {
    return false;
  }
  updateCubeEye(); // picked as the camera looks now (mitcad#774)
  const NCollection_Vec2<int> pixel = toDevicePixels(position);
  m_context->MoveTo(pixel.x(), pixel.y(), m_view, false);
  return !occ::handle<AIS_ViewCubeOwner>::DownCast(m_context->DetectedOwner()).IsNull();
}

void OcctViewer::cameraMoved() { m_restTimer->start(); }

void OcctViewer::logViewArea() {
  // Where the view is in the window, for UI tests that click in it.
  const QPoint corner = mapTo(window(), QPoint(0, 0));
  qDebug().noquote() << QStringLiteral("View area %1 %2 %3 %4")
                            .arg(corner.x())
                            .arg(corner.y())
                            .arg(width())
                            .arg(height());
}

void OcctViewer::logViewSizes() {
  // After a resize (mitcad#2422): the widget's size, its size in device
  // pixels, the size OCCT draws and picks at and, in the view's own EGL
  // context, the frame read back from it. A view whose drawn size did not
  // follow the window shows black margins or a cut picture, and its picks
  // miss what it shows: said in the log, for a user's report.
  if (!m_glAttached || m_view->Window().IsNull()) {
    return;
  }
  const qreal ratio = devicePixelRatioF();
  const QSize device(std::max(1, qRound(width() * ratio)), std::max(1, qRound(height() * ratio)));
  int drawnWidth = 0;
  int drawnHeight = 0;
  m_view->Window()->Size(drawnWidth, drawnHeight);
  const QSize drawn(drawnWidth, drawnHeight);
  QString line = QStringLiteral("View size: %1, device pixels %2x%3, drawn %4x%5")
                     .arg(viewSizeText(*this))
                     .arg(device.width())
                     .arg(device.height())
                     .arg(drawn.width())
                     .arg(drawn.height());
  QSize readBack = device;
#ifdef MITCAD_OCCT_EGL
  if (m_viewEgl != nullptr && m_viewEgl->context != nullptr && !m_viewEgl->frame.isNull()) {
    readBack = m_viewEgl->frame.size();
    line += QStringLiteral(", read back %1x%2").arg(readBack.width()).arg(readBack.height());
  }
#endif
  // Info, so that the session log a user sends with a report has it
  // (mitcad#2471: GitHub mitcad/Mitcad#672's log had no size after the
  // window was resized, only the missing "View: resized to" line).
  qInfo().noquote() << line;
  if (drawn != device || readBack != device) {
    qWarning().noquote() << QStringLiteral("3D view: drawn at %1x%2 pixels (read back %3x%4), but the view is %5x%6 "
                                           "pixels: the picture and the picks do not fit the window")
                                .arg(drawn.width())
                                .arg(drawn.height())
                                .arg(readBack.width())
                                .arg(readBack.height())
                                .arg(device.width())
                                .arg(device.height());
  }
}

void OcctViewer::logCamera() {
  // View › Turntable keeps it moving (mitcad#3249), and so does a held drag
  // of the orientation cube's Pan or Zoom control (mitcad#3794), also when
  // the application's button state does not show it (input sent to the
  // control): its rest is where it was let go, not a pause of the drag.
  // Export Turntable's Preview too (mitcad#5433): its frames keep their
  // projection, as the export's do.
  const bool moving = !ViewAnimation()->IsStopped() || QGuiApplication::mouseButtons() != Qt::NoButton ||
                      m_turntable.has_value() || m_cubeNavigate.has_value() || !m_turntablePreviewLast.IsNull();
  if (moving) {
    m_restTimer->start();
    return;
  }
  // The projection Perspective with Orthographic Faces gives the camera at
  // rest (mitcad#2473), also where no frame has applied it yet.
  if (m_orthographicFaces && followFaces(*m_view->Camera())) {
    m_view->Invalidate();
    requestFrame();
  }
  const occ::handle<Graphic3d_Camera>& current = m_view->Camera();
  if (m_resizeToLog) {
    // The view's size and the height it shows once a resize rests, with
    // the window's state (mitcad#1000): a report's framing read from the
    // log.
    m_resizeToLog = false;
    const Qt::WindowStates state = window()->windowState();
    const QString stateText = state.testFlag(Qt::WindowFullScreen) ? QStringLiteral(", full screen")
                                : state.testFlag(Qt::WindowMaximized) ? QStringLiteral(", maximized")
                                                                      : QString();
    qInfo().noquote() << QStringLiteral("View: resized to %1%2, scale %3 mm per view height")
                             .arg(viewSizeText(*this), stateText)
                             .arg(visibleHeight(), 0, 'f', 3);
  }
  if (m_sizesToLog) {
    m_sizesToLog = false;
    logViewSizes();
  }
  // The projection in use (stereo: Anaglyph 3D, mitcad#1449) and, with
  // Perspective with Orthographic Faces, the mode (mitcad#2473):
  // "(orthographic, perspective with orthographic faces)".
  const QString mode = m_orthographicFaces
                           ? QStringLiteral(", %1").arg(cameraProjectionText(CameraProjection::PerspectiveOrthographicFaces))
                           : QString();
  const QString text = QStringLiteral("Camera direction %1 up %2 (%3%4)")
                           .arg(vectorText(current->Direction().XYZ()), vectorText(current->Up().XYZ()),
                                projectionName(), mode);
  // The grid's spacing once it changes (UI tests check it against the zoom),
  // in the design's unit (mitcad#1210).
  const double step = m_gridShown ? gridStep() : 0.0;
  if (step != m_loggedGridStep) {
    m_loggedGridStep = step;
    if (step > 0.0) {
      qDebug().noquote() << QStringLiteral("Layout grid %1, major %2, %3 px apart")
                                .arg(gridSpacingText(step, m_gridUnit),
                                     gridSpacingText(step * layoutGridMajor(step, m_gridUnit), m_gridUnit))
                                .arg(step * height() / current->ViewDimensions().Y(), 0, 'f', 1);
    }
  }
  // Where the camera looks from and how far it shows: a zoom or a pan keeps
  // the direction (no new camera line) but moves the places listeners log
  // (the datums' pick places), so it rests too.
  const gp_Pnt eye = current->Eye();
  const QString view = QStringLiteral("%1 %2 %3 %4")
                           .arg(eye.X(), 0, 'g', 9)
                           .arg(eye.Y(), 0, 'g', 9)
                           .arg(eye.Z(), 0, 'g', 9)
                           .arg(current->Scale(), 0, 'g', 9);
  // The field of view of a perspective or stereo camera once it changes
  // (mitcad#1717), with its focal length on a 35 mm frame and the height
  // the view shows at the target, after the camera's line.
  const QString lens = current->IsOrthographic()
                           ? QString()
                           : QStringLiteral("%1 %2").arg(current->FOVy(), 0, 'f', 3).arg(projectionName());
  const auto logLens = [this, &current, &lens] {
    if (lens == m_loggedLens) {
      return;
    }
    m_loggedLens = lens;
    if (!lens.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Camera field of view %1 degrees, focal length %2 mm (%3), visible "
                                           "height %4 mm at the target")
                                .arg(current->FOVy(), 0, 'f', 1)
                                .arg(mitcad::focalLengthForFieldOfView(current->FOVy()), 0, 'f', 1)
                                .arg(projectionName())
                                .arg(current->ViewDimensions().Y(), 0, 'f', 3);
    }
  };
  if (text == m_loggedCamera) {
    logLens();
    if (view != m_restedView) {
      m_restedView = view;
      logOriginSize(); // as below (mitcad#1748)
      emit cameraRested();
    }
    return;
  }
  m_loggedCamera = text;
  m_restedView = view;
  updateCubeArrows();
  logCubeAxes(); // the axis triad turned with the camera (mitcad#5669)
  // Only on request: every place of the cube's corner is tried. Before the
  // camera's line, so that the places are there when a test reads it. Not
  // before the view has its window: picking then crashes in OCCT's selector
  // (a design opened at start-up, before the window appears). The resize
  // that shows the window logs the camera again.
  if (qEnvironmentVariableIsSet("MITCAD_LOG_ORIENTATION_CUBE") && m_cubeShown && !m_view->Window().IsNull() &&
      isVisible()) {
    logOrientationCube();
  }
  qDebug().noquote() << text;
  logLens();
  logOriginSize(); // the origin's size as the rested view draws it (mitcad#1748)
  emit cameraRested();
}

void OcctViewer::logOrientationCube() {
  // Where a click hits each face, edge and corner of the cube in sight: of
  // the places on a grid that pick it, the one nearest their middle whose
  // neighbours pick it too. The cube's own perspective as the camera looks
  // now, as the next frame draws it.
  updateCubeEye();
  constexpr int kStep = 2;
  const QRect area = cubeArea().toRect();
  const int columns = area.width() / kStep;
  const int rows = area.height() / kStep;
  // The part each place picks, -1 for none. A pick at every place took about
  // a second, each time the camera came to rest (mitcad#6429): the places in
  // the middle of a part and beside the cube are told by those around them.
  constexpr int kPitch = 4;
  const std::vector<int> grid = pickGrid(columns, rows, kPitch, [&](int i, int j) {
    const NCollection_Vec2<int> pixel =
        toDevicePixels(QPointF(area.left() + i * kStep, area.top() + j * kStep));
    m_context->MoveTo(pixel.x(), pixel.y(), m_view, false);
    const auto owner = occ::handle<AIS_ViewCubeOwner>::DownCast(m_context->DetectedOwner());
    return owner.IsNull() ? -1 : static_cast<int>(owner->MainOrientation());
  });
  const auto at = [&](int i, int j) { return grid[static_cast<std::size_t>(j * columns + i)]; };
  std::map<int, std::vector<std::pair<int, int>>> places;
  // The extent of the places that pick the cube (grid cells).
  int pickLeft = columns;
  int pickTop = rows;
  int pickRight = -1;
  int pickBottom = -1;
  for (int j = 0; j < rows; ++j) {
    for (int i = 0; i < columns; ++i) {
      const int part = at(i, j);
      if (part >= 0) {
        places[part].emplace_back(i, j);
        pickLeft = std::min(pickLeft, i);
        pickTop = std::min(pickTop, j);
        pickRight = std::max(pickRight, i);
        pickBottom = std::max(pickBottom, j);
      }
    }
  }
  m_context->ClearDetected(false);
  m_cubeHoverLogged = -1; // the hover cleared: the next one is logged (mitcad#5886)
  const QPoint corner = mapTo(window(), area.topLeft());
  qDebug().noquote() << "Orientation cube places:";
  for (const auto& [orientation, cells] : places) {
    double mx = 0.0;
    double my = 0.0;
    for (const auto& [i, j] : cells) {
      mx += i;
      my += j;
    }
    mx /= double(cells.size());
    my /= double(cells.size());
    std::optional<std::pair<int, int>> best;
    double bestDistance = 0.0;
    for (const auto& [i, j] : cells) {
      const bool inside = i > 0 && j > 0 && i + 1 < columns && j + 1 < rows &&
                          at(i - 1, j) == orientation && at(i + 1, j) == orientation &&
                          at(i, j - 1) == orientation && at(i, j + 1) == orientation;
      const double distance = std::hypot(i - mx, j - my);
      if (inside && (!best || distance < bestDistance)) {
        best = std::make_pair(i, j);
        bestDistance = distance;
      }
    }
    if (!best) {
      continue; // seen edge-on
    }
    qDebug().noquote() << QStringLiteral("Orientation cube %1 at %2,%3")
                              .arg(cubeName(static_cast<V3d_TypeOfOrientation>(orientation)))
                              .arg(corner.x() + best->first * kStep)
                              .arg(corner.y() + best->second * kStep);
  }
  // How much of the view's pixels each part in sight picks (mitcad#1620:
  // the edges' and corners' zones against the faces'), in square pixels of
  // the window, in the order of the parts above.
  QStringList zones;
  for (const auto& [orientation, cells] : places) {
    zones << QStringLiteral("%1 %2")
                 .arg(cubeName(static_cast<V3d_TypeOfOrientation>(orientation)))
                 .arg(static_cast<qsizetype>(cells.size()) * kStep * kStep);
  }
  if (!zones.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Orientation cube zones: %1").arg(zones.join(QStringLiteral(", ")));
  }
  // The cube's outline as drawn and the extent of its picks, in window
  // pixels, with the camera's direction and projection and the cube's, and
  // how the cube is drawn (mitcad#766, mitcad#774: an orthographic or
  // perspective cube is the same in either view projection; mitcad#2641:
  // Follow the View draws it as one of them; UI tests compare them).
  const QRectF outline = cubeOutline();
  if (!outline.isEmpty() && pickRight >= 0) {
    const QPoint from = mapTo(window(), QPoint(qRound(outline.left()), qRound(outline.top())));
    const QPoint to = mapTo(window(), QPoint(qRound(outline.right()), qRound(outline.bottom())));
    const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
    qDebug().noquote() << QStringLiteral("Orientation cube outline %1,%2 to %3,%4, picks %5,%6 to %7,%8, "
                                         "looking %9 (%10), cube %11 (%12)")
                              .arg(from.x())
                              .arg(from.y())
                              .arg(to.x())
                              .arg(to.y())
                              .arg(corner.x() + pickLeft * kStep)
                              .arg(corner.y() + pickTop * kStep)
                              .arg(corner.x() + pickRight * kStep)
                              .arg(corner.y() + pickBottom * kStep)
                              .arg(vectorText(camera->Direction().XYZ()), projectionName(),
                                   cubeProjectionId(m_cubeProjection),
                                   cubeInPerspective() ? QStringLiteral("perspective")
                                                       : QStringLiteral("orthographic"));
  }
  requestFrame();
}

QRectF OcctViewer::cubeOutline() const {
  if (m_view->Window().IsNull() || m_orientationCube->TransformPersistence().IsNull()) {
    return {};
  }
  int width = 0;
  int height = 0;
  m_view->Window()->Size(width, height);
  if (width <= 0 || height <= 0) {
    return {};
  }
  // As OpenGl_Structure draws it: the view's projection after the world-view
  // matrix the persistence makes (for an orthographic cube in a perspective
  // view it undoes the perspective projection).
  const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
  const NCollection_Mat4<double>& projection = camera->ProjectionMatrix();
  NCollection_Mat4<double> worldView = camera->OrientationMatrix();
  m_orientationCube->TransformPersistence()->Apply(camera, projection, worldView, width, height);
  const NCollection_Mat4<double> toClip = projection * worldView;
  // The box: the faces lie this far from its middle (ViewCube.cpp).
  const double half = m_orientationCube->Size() * 0.5 + m_orientationCube->BoxFacetExtension();
  double left = std::numeric_limits<double>::max();
  double top = std::numeric_limits<double>::max();
  double right = std::numeric_limits<double>::lowest();
  double bottom = std::numeric_limits<double>::lowest();
  for (int i = 0; i < 8; ++i) {
    // Where the cube's own perspective (mitcad#774) puts the corner.
    const gp_XYZ at = viewCubePoint(*m_orientationCube, gp_XYZ((i & 1) != 0 ? half : -half,
                                                               (i & 2) != 0 ? half : -half,
                                                               (i & 4) != 0 ? half : -half));
    const NCollection_Vec4<double> boxCorner(at.X(), at.Y(), at.Z(), 1.0);
    const NCollection_Vec4<double> clip = toClip * boxCorner;
    if (clip.w() <= 0.0) {
      return {};
    }
    // Normalised device coordinates to device pixels, y down.
    const double x = (clip.x() / clip.w() + 1.0) * 0.5 * width;
    const double y = (1.0 - clip.y() / clip.w()) * 0.5 * height;
    left = std::min(left, x);
    top = std::min(top, y);
    right = std::max(right, x);
    bottom = std::max(bottom, y);
  }
  const qreal ratio = devicePixelRatioF();
  return QRectF(QPointF(left / ratio, top / ratio), QPointF(right / ratio, bottom / ratio));
}

CameraState OcctViewer::camera() const {
  occ::handle<Graphic3d_Camera> current = new Graphic3d_Camera();
  current->Copy(m_view->Camera());
  // At rest, the projection Perspective with Orthographic Faces gives it
  // (mitcad#2473), also before the next frame has applied it.
  const occ::handle<AIS_AnimationCamera>& animation = ViewAnimation();
  if (m_editingSketch2d || animation.IsNull() || animation->IsStopped()) {
    followFaces(*current);
  }
  CameraState state;
  state.eye = current->Eye();
  state.target = current->Center();
  state.up = current->Up();
  // A stereo camera (Anaglyph 3D, mitcad#1449) is a perspective one.
  state.perspective = !current->IsOrthographic();
  state.height = current->ViewDimensions().Y();
  state.orthographicFaces = m_orthographicFaces;
  return state;
}

CameraState OcctViewer::pendingCamera() const {
  occ::handle<Graphic3d_Camera> pending = new Graphic3d_Camera();
  pending->Copy(m_view->Camera());
  const occ::handle<AIS_AnimationCamera>& animation = ViewAnimation();
  if (!animation.IsNull() && !animation->IsStopped() && !animation->CameraEnd().IsNull()) {
    pending->Copy(animation->CameraEnd());
  }
  if (m_fitPending) {
    fitPending(pending);
  }
  followFaces(*pending); // mitcad#2473
  CameraState state{pending->Eye(), pending->Center(), pending->Up(), !pending->IsOrthographic(),
                    pending->ViewDimensions().Y()};
  state.orthographicFaces = m_orthographicFaces;
  return state;
}

void OcctViewer::setCamera(const CameraState& state) { placeCamera(state, true); }

bool OcctViewer::placeCamera(const CameraState& state, bool glide) {
  // Not a number (a stored view that is broken) fails these too.
  if (!(state.eye.Distance(state.target) > Precision::Confusion()) || !(state.height > 0.0) ||
      !std::isfinite(state.height)) {
    return false;
  }
  return runViewOperation(QStringLiteral("camera"), [this, &state, glide] {
    m_viewStep = "the camera";
    occ::handle<Graphic3d_Camera> end = new Graphic3d_Camera();
    end->Copy(m_view->Camera());
    // Perspective with Orthographic Faces (mitcad#2473) is the camera's,
    // as its projection is: perspective but along a face direction.
    m_orthographicFaces = state.orthographicFaces;
    const bool perspective = state.perspective || state.orthographicFaces;
    end->SetProjectionType(perspective ? Graphic3d_Camera::Projection_Perspective
                                       : Graphic3d_Camera::Projection_Orthographic);
    if (m_anaglyph) {
      // Anaglyph 3D stays on (mitcad#1449): the view's projection is the
      // one it goes back to.
      m_monoPerspective = perspective;
      keepProjection(*end);
    }
    end->SetEyeAndCenter(state.eye, state.target);
    // Square to the direction (mitcad#773): an up along it makes no view.
    end->SetUp(upAcross(end->Direction(), state.up.XYZ()));
    end->OrthogonalizeUp();
    // The stored height is what the view shows (camera(): ViewDimensions);
    // OCCT's scale is the shorter side, so a view taller than wide takes
    // the height times its aspect (mitcad#959).
    setVisibleHeight(*end, state.height);
    followFaces(*end);
    m_viewStep = "the camera's move";
    if (glide) {
      moveCamera(end);
      return;
    }
    AbortViewAnimation();
    m_view->Camera()->Copy(end);
    m_view->Invalidate();
    cameraMoved();
    requestFrame();
  });
}

void OcctViewer::setPerspective(bool perspective) {
  setCameraProjection(perspective ? CameraProjection::Perspective : CameraProjection::Orthographic);
}

void OcctViewer::setCameraProjection(CameraProjection projection) {
  const bool perspective = projection != CameraProjection::Orthographic;
  m_orthographicFaces = projection == CameraProjection::PerspectiveOrthographicFaces;
  noteCameraCause(CameraCause::Projection); // live MCP's camera resource (mitcad#3224)
  if (m_anaglyph) {
    // The camera stays a stereo one (mitcad#1449); this is the projection
    // Anaglyph 3D goes back to.
    m_monoPerspective = perspective;
    return;
  }
  if (m_orthographicFaces) {
    // Perspective with Orthographic Faces (mitcad#2473): what it gives
    // along the camera's direction now, the height at the target kept; an
    // animation on its way goes on with its ends in the mode.
    followFacesInView();
  } else {
    endViewAnimation();
    Graphic3d_Camera& camera = *m_view->Camera();
    if (camera.IsOrthographic() == perspective) {
      mitcad::setProjectionKeepingHeight(camera, !perspective);
    }
  }
  m_view->Invalidate();
  cameraMoved();
  requestFrame();
}

CameraProjection OcctViewer::cameraProjection() const {
  if (m_orthographicFaces) {
    return CameraProjection::PerspectiveOrthographicFaces;
  }
  return (m_anaglyph ? m_monoPerspective : isPerspective()) ? CameraProjection::Perspective
                                                            : CameraProjection::Orthographic;
}

QString cameraProjectionText(CameraProjection projection) {
  switch (projection) {
  case CameraProjection::Perspective:
    return QStringLiteral("perspective");
  case CameraProjection::PerspectiveOrthographicFaces:
    return QStringLiteral("perspective with orthographic faces");
  case CameraProjection::Orthographic:
    break;
  }
  return QStringLiteral("orthographic");
}

bool OcctViewer::followFaces(Graphic3d_Camera& camera) const {
  if (!m_orthographicFaces || m_anaglyph) {
    return false;
  }
  // Outside 2D sketch editing, a 3D mouse motion is perspective once it
  // turns the view (mitcad#4106: a pan or a push with Lock Rotation keeps
  // a face's orthographic view), Fly and Camera turns included, and so is
  // live MCP's camera stream (mitcad#3224). The face rule resumes once the
  // motion rests or the stream ends.
  const bool turningMotion = m_spaceMouseTurnsView || m_cameraMotion.active;
  return mitcad::followFaceProjection(camera, m_editingSketch2d, turningMotion);
}

void OcctViewer::followFacesInView() {
  if (!m_orthographicFaces || m_anaglyph) {
    return;
  }
  const occ::handle<AIS_AnimationCamera>& animation = ViewAnimation();
  if (!animation.IsNull() && !animation->IsStopped()) {
    // The animation sets the view's camera from its ends in each frame
    // (Graphic3d_Camera::Interpolate starts from a copy of its start and
    // ends on a copy of its end): the end gets the mode's projection, and
    // both ends stay orthographic in the 2D editor. Outside it a turn
    // starts in perspective and ends with the direction-based projection.
    const occ::handle<Graphic3d_Camera>& start = animation->CameraStart();
    const occ::handle<Graphic3d_Camera>& end = animation->CameraEnd();
    if (!start.IsNull() && !end.IsNull()) {
      followFaces(*end);
      if (m_editingSketch2d || mitcad::alongSameFace(start->Direction(), end->Direction())) {
        followFaces(*start);
      } else {
        mitcad::setProjectionKeepingHeight(*start, false);
      }
    }
    if (!m_editingSketch2d) {
      return;
    }
  }
  if (followFaces(*m_view->Camera())) {
    m_view->Invalidate();
    cameraMoved(); // the camera's line names the projection it switched to
  }
}

bool OcctViewer::isPerspective() const {
  // A stereo camera (Anaglyph 3D, mitcad#1449) is a perspective one.
  return !m_view->Camera()->IsOrthographic();
}

QString OcctViewer::projectionName() const {
  if (m_view->Camera()->IsStereo()) {
    return QStringLiteral("stereo");
  }
  return isPerspective() ? QStringLiteral("perspective") : QStringLiteral("orthographic");
}

void OcctViewer::keepProjection(Graphic3d_Camera& camera) const {
  // Each switch keeps the height shown at the target (mitcad#4773): an
  // orthographic camera's scale is apart from its eye, so the switch goes
  // through the perspective with the height kept (view/StereoProjection.hpp).
  // Then the focal length in force (mitcad#1717), the model as large at
  // the target as before.
  if (m_anaglyph) {
    mitcad::setStereoKeepingHeight(camera);
    camera.SetIOD(Graphic3d_Camera::IODType_Relative, m_stereoDepth);
    camera.SetZFocus(Graphic3d_Camera::FocusType_Relative, m_stereoConvergence);
    mitcad::setFieldOfViewKeepingHeight(camera, m_anaglyphFieldOfView);
  } else if (camera.IsStereo()) {
    mitcad::setMonoKeepingHeight(camera, !m_monoPerspective, m_perspectiveFieldOfView);
  } else {
    mitcad::setFieldOfViewKeepingHeight(camera, m_perspectiveFieldOfView);
  }
  // Perspective with Orthographic Faces (mitcad#2473): a mono camera put
  // back (Anaglyph 3D off, a sketch's camera) in the projection it gives.
  followFaces(camera);
}

void OcctViewer::endViewAnimation() {
  finishSketchGlide(QStringLiteral("ended at its end"));
  const occ::handle<AIS_AnimationCamera>& animation = ViewAnimation();
  if (!animation.IsNull() && !animation->IsStopped()) {
    const occ::handle<Graphic3d_Camera> end = animation->CameraEnd();
    AbortViewAnimation();
    if (!end.IsNull()) {
      m_view->Camera()->Copy(end);
    }
  }
}

bool OcctViewer::isStereo() const {
  return m_view->Camera()->IsStereo() && m_view->RenderingParams().StereoMode == Graphic3d_StereoMode_Anaglyph;
}

void OcctViewer::setAnaglyph(bool on) {
  if (on == m_anaglyph) {
    return;
  }
  // An animation ends where it was going: its cameras have the projection
  // it started with. (A pending fit keeps the projection it finds.)
  endViewAnimation();
  const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
  if (on) {
    // Perspective with Orthographic Faces (mitcad#2473) is a perspective
    // one, also while it is orthographic at a face.
    m_monoPerspective = m_orthographicFaces || !camera->IsOrthographic();
    Graphic3d_RenderingParams& params = m_view->ChangeRenderingParams();
    params.StereoMode = Graphic3d_StereoMode_Anaglyph;
    params.AnaglyphFilter = Graphic3d_RenderingParams::Anaglyph_RedCyan_Optimized;
    params.ToReverseStereo = false;
  }
  m_anaglyph = on;
  keepProjection(*camera);
  m_view->Invalidate();
  if (isStereo()) {
    qDebug().noquote() << QStringLiteral("Anaglyph 3D on: stereo camera, red/cyan, stereo depth %1 %, convergence %2 %")
                              .arg(qRound(m_stereoDepth * 100.0))
                              .arg(qRound(m_stereoConvergence * 100.0));
  } else {
    // Off, or on where the camera did not become a stereo one.
    qDebug().noquote() << QStringLiteral("Anaglyph 3D %1: %2 camera")
                              .arg(on ? QStringLiteral("not shown") : QStringLiteral("off"), projectionName());
  }
  // The camera's line again with its projection, also where it did not move.
  m_loggedCamera.clear();
  cameraMoved();
  requestFrame();
}

void OcctViewer::setStereoParameters(double depth, double convergence) {
  if (!(depth > 0.0) || !(convergence > 0.0) || !std::isfinite(depth) || !std::isfinite(convergence)) {
    return;
  }
  if (depth == m_stereoDepth && convergence == m_stereoConvergence) {
    return;
  }
  m_stereoDepth = depth;
  m_stereoConvergence = convergence;
  qDebug().noquote() << QStringLiteral("Anaglyph 3D: stereo depth %1 %, convergence %2 %")
                            .arg(qRound(depth * 100.0))
                            .arg(qRound(convergence * 100.0));
  if (!m_anaglyph) {
    return;
  }
  keepProjection(*m_view->Camera());
  m_view->Invalidate();
  requestFrame();
}

void OcctViewer::setFocalLengths(double perspective, double anaglyph) {
  if (!(perspective > 0.0) || !(anaglyph > 0.0) || !std::isfinite(perspective) || !std::isfinite(anaglyph)) {
    return;
  }
  if (perspective == m_focalLength && anaglyph == m_anaglyphFocalLength) {
    return;
  }
  m_focalLength = perspective;
  m_anaglyphFocalLength = anaglyph;
  m_perspectiveFieldOfView = mitcad::fieldOfViewForFocalLength(perspective);
  m_anaglyphFieldOfView = mitcad::fieldOfViewForFocalLength(anaglyph);
  qDebug().noquote() << QStringLiteral("View: focal length %1 mm, anaglyph focal length %2 mm")
                            .arg(perspective, 0, 'g', 4)
                            .arg(anaglyph, 0, 'g', 4);
  // An animation's cameras keep the field of view it started with.
  endViewAnimation();
  keepProjection(*m_view->Camera());
  m_view->Invalidate();
  cameraMoved(); // the camera's field of view logged once it rests
  requestFrame();
}

double OcctViewer::focalLength() const { return mitcad::focalLengthForFieldOfView(fieldOfView()); }

QString cubeProjectionId(CubeProjection projection) {
  switch (projection) {
  case CubeProjection::Orthographic:
    return QStringLiteral("orthographic");
  case CubeProjection::Perspective:
    return QStringLiteral("perspective");
  case CubeProjection::FollowView:
    break;
  }
  return QStringLiteral("follow-view");
}

void OcctViewer::setCubeProjection(CubeProjection projection) {
  if (projection == m_cubeProjection) {
    return;
  }
  m_cubeProjection = projection;
  // Its own perspective or none, drawn and picked so (the transform
  // persistence is the same in each).
  updateCubeEye();
  qDebug().noquote() << QStringLiteral("Orientation cube projection %1").arg(cubeProjectionId(projection));
  // Its places and outline logged again when the camera rests (UI tests),
  // also where the camera did not move.
  m_loggedCamera.clear();
  cameraMoved();
  requestFrame();
}

bool OcctViewer::cubeInPerspective() const {
  switch (m_cubeProjection) {
  case CubeProjection::Orthographic:
    return false;
  case CubeProjection::Perspective:
    return true;
  case CubeProjection::FollowView:
    break;
  }
  // Follow the View (mitcad#2641): the camera's projection, centred on the
  // cube as the cube's own Perspective is; Perspective with Orthographic
  // Faces thus orthographic at a face and perspective off it. A stereo
  // camera (Anaglyph 3D) by the mono projection it goes back to, the same
  // for both eyes.
  const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
  return camera->IsStereo() ? m_monoPerspective : !camera->IsOrthographic();
}

bool OcctViewer::updateCubeEye() {
  // The eye is kept also while the cube has no perspective of its own, so
  // that one switched on starts from where the camera looks.
  const bool eyeMoved = setViewCubeEye(*m_orientationCube, m_view->Camera()->Direction().Reversed());
  const bool projectionChanged = setViewCubePerspective(*m_orientationCube, cubeInPerspective());
  if (!eyeMoved && !projectionChanged) {
    return false;
  }
  if (m_context->IsDisplayed(m_orientationCube)) {
    m_context->Redisplay(m_orientationCube, false);
    m_context->RecomputeSelectionOnly(m_orientationCube); // picked as drawn
  }
  return true;
}

// ---------------------------------------------------------------------------
// Display settings (U5)

void OcctViewer::bindGestures() {
  auto& gestures = ChangeMouseGestureMap();
  gestures.Clear();
  // A window selection with or without the keys that add to a selection.
  gestures.Bind(Aspect_VKeyMouse_LeftButton, AIS_MouseGesture_SelectRectangle);
  gestures.Bind(Aspect_VKeyMouse_LeftButton | Aspect_VKeyFlags_CTRL,
                AIS_MouseGesture_SelectRectangle);
  gestures.Bind(Aspect_VKeyMouse_LeftButton | Aspect_VKeyFlags_SHIFT,
                AIS_MouseGesture_SelectRectangle);
  gestures.Bind(Aspect_VKeyMouse_LeftButton | kCtrlShift, AIS_MouseGesture_SelectRectangle);
  // Dragging the orientation cube orbits, past the edge of the screen with
  // the pointer hidden (hideCubeDragPointer, mitcad#4234).
  gestures.Bind(Aspect_VKeyMouse_LeftButton | kCubeDrag, AIS_MouseGesture_RotateOrbit);
  const auto gesture = [](NavigationAction action) {
    switch (action) {
    case NavigationAction::Orbit: return AIS_MouseGesture_RotateOrbit;
    case NavigationAction::Pan: return AIS_MouseGesture_Pan;
    // Up and down (mitcad#1867): OCCT's plain zoom gesture follows the
    // sideways motion only.
    case NavigationAction::Zoom: return AIS_MouseGesture_ZoomVertical;
    case NavigationAction::None: return AIS_MouseGesture_NONE;
    }
    return AIS_MouseGesture_NONE;
  };
  const auto bindings = m_navigation.scheme == NavigationScheme::Custom ? m_navigation.customBindings
                                                                        : navigationBindings(m_navigation.scheme);
  m_middleRightBound = false;
  m_middleTapBound = false;
  m_leftRightBound = false;
  for (const auto& binding : bindings) {
    if (!navigationBindingAllowed(binding) || binding.action == NavigationAction::None ||
        binding.input == NavigationInput::TrackpadScroll || binding.input == NavigationInput::PointerMove ||
        binding.input == NavigationInput::ThreeFingerScroll) { // no button's (mitcad#3398)
      continue;
    }
    // The middle and the right button together (mitcad#3138): both held,
    // or the middle one after a right tap (kMiddleTap).
    if (binding.input == NavigationInput::MiddleRightButtons) {
      gestures.Bind(Aspect_VKeyMouse_MiddleButton | Aspect_VKeyMouse_RightButton, gesture(binding.action));
      m_middleRightBound = true;
      continue;
    }
    if (binding.input == NavigationInput::MiddleRightTap) {
      gestures.Bind(Aspect_VKeyMouse_MiddleButton | kMiddleTap, gesture(binding.action));
      m_middleRightBound = true;
      m_middleTapBound = true;
      continue;
    }
    // The left and the right button together (mitcad#3864): with their own
    // flag, which startLeftRightChord gives the view.
    if (binding.input == NavigationInput::LeftRightButtons) {
      gestures.Bind(kLeftRightButtons | kLeftRightDrag, gesture(binding.action));
      m_leftRightBound = true;
      continue;
    }
    const Aspect_VKeyMouse button = binding.input == NavigationInput::LeftButton ? Aspect_VKeyMouse_LeftButton
                                  : binding.input == NavigationInput::MiddleButton ? Aspect_VKeyMouse_MiddleButton
                                                                                  : Aspect_VKeyMouse_RightButton;
    const auto flags = binding.f4 ? kF4Drag : toVKeyFlags(binding.modifiers);
    gestures.Bind(button | flags, gesture(binding.action));
  }
  if (!m_middleRightBound) {
    m_middleRight.cancel();
  }
  if (!m_leftRightBound) {
    m_leftRight.reset();
  }
  if (navigationScrollFollowsTable(m_navigation.scheme)) {
    gestures.Bind(Aspect_VKeyMouse_LeftButton | kScrollPan, AIS_MouseGesture_Pan);
    gestures.Bind(Aspect_VKeyMouse_LeftButton | kScrollOrbit, AIS_MouseGesture_RotateOrbit);
  } else if (navigationPansRecognizedTouchpad(m_navigation.scheme)) {
    // The default mapping's two-finger pan on a recognized touchpad
    // (mitcad#3794, wheelEvent): the scroll's drag, as in the Trackpad
    // schemes.
    gestures.Bind(Aspect_VKeyMouse_LeftButton | kScrollPan, AIS_MouseGesture_Pan);
  }
  // The pointer move gesture (mitcad#2784): whatever row began it, its
  // drag pans, orbits or zooms up and down as a drag bound to that action.
  gestures.Bind(Aspect_VKeyMouse_LeftButton | kMovePan, AIS_MouseGesture_Pan);
  gestures.Bind(Aspect_VKeyMouse_LeftButton | kMoveOrbit, AIS_MouseGesture_RotateOrbit);
  gestures.Bind(Aspect_VKeyMouse_LeftButton | kMoveZoom, AIS_MouseGesture_ZoomVertical);
}

void OcctViewer::setNavigation(const NavigationSettings& settings) {
  endScrollDrag(); // the gestures are bound anew
  endPointerMove();
  cancelPointerInteraction();
  if (settings.orbitCenter != m_navigation.orbitCenter) {
    qDebug().noquote() << QStringLiteral("View orbit center: %1").arg(QLatin1String(orbitCenterId(settings.orbitCenter)));
  }
  if (settings.keepZoomOnFaces != m_navigation.keepZoomOnFaces) {
    qDebug().noquote() << QStringLiteral("View face turns: %1")
                              .arg(settings.keepZoomOnFaces ? QStringLiteral("keep the zoom") : QStringLiteral("fit"));
  }
  if (settings.middleClickAccepts != m_navigation.middleClickAccepts) {
    // Middle click accepts (mitcad#4136).
    qDebug().noquote() << QStringLiteral("View middle click accepts: %1")
                              .arg(settings.middleClickAccepts ? QStringLiteral("on") : QStringLiteral("off"));
  }
  if (settings.orbitStyle != m_navigation.orbitStyle) {
    // The orbit style (mitcad#5956).
    qDebug().noquote() << QStringLiteral("View orbit style: %1").arg(QLatin1String(orbitStyleId(settings.orbitStyle)));
  }
  if (settings.orbitEdgeRoll != m_navigation.orbitEdgeRoll) {
    // Roll near the edge (mitcad#5006).
    qDebug().noquote() << QStringLiteral("View roll near the edge: %1")
                              .arg(settings.orbitEdgeRoll ? QStringLiteral("on") : QStringLiteral("off"));
  }
  if (!settings.animate) {
    finishWheelGlide(); // Smooth view transitions off: the wheel zooms at once (mitcad#3367)
  }
  m_navigation = settings;
  m_navigation.customBindings = normalizedNavigationBindings(settings.customBindings, NavigationScheme::Custom);
  m_navigation.orbitSpeed = sanitizeNavigationSpeed(settings.orbitSpeed);
  m_navigation.panSpeed = sanitizeNavigationSpeed(settings.panSpeed);
  m_navigation.zoomSpeed = sanitizeNavigationSpeed(settings.zoomSpeed);
  m_navigation.trackpadSpeed = sanitizeNavigationSpeed(settings.trackpadSpeed);
  m_navigation.spaceMouse.speed = sanitizeSpaceMouseSpeed(settings.spaceMouse.speed);
  m_panRemainder = {};
  bindGestures();
  SetOrbitAcceleration(float(m_navigation.orbitSpeed));
  SetLockOrbitZUp(settings.constrainedOrbit());
  emit navigationChanged(); // the 3D mouse follows (mitcad#951)
}

namespace {

// Where the camera is, to tell whether a navigation moved it (mitcad#2369).
struct CameraPose {
  gp_Pnt eye;
  gp_Pnt center;
  gp_Dir up;
  double scale = 1.0;
};

CameraPose cameraPose(const Graphic3d_Camera& camera) {
  return {camera.Eye(), camera.Center(), camera.Up(), camera.Scale()};
}

// Whether the camera moved from `before`: more than rounding noise against
// its distance to what it looks at (a press without a move computes the same
// camera again).
bool cameraMovedFrom(const CameraPose& before, const Graphic3d_Camera& camera) {
  const CameraPose now = cameraPose(camera);
  const double span = std::max(1.0, before.eye.Distance(before.center));
  const double tolerance = 1e-9 * span;
  return now.eye.Distance(before.eye) > tolerance || now.center.Distance(before.center) > tolerance ||
         now.up.Angle(before.up) > 1e-9 || std::abs(now.scale - before.scale) > 1e-9 * std::max(1.0, before.scale);
}

} // namespace

void OcctViewer::stepSketchGlide(bool beforeFrame) {
  if (!m_sketchGlide) {
    return;
  }
  const occ::handle<AIS_AnimationCamera>& animation = ViewAnimation();
  if (beforeFrame) {
    // The glide's clock starts with its first frame (mitcad#4293): the work
    // that follows entering a sketch (the scene, the palette, the cards)
    // would otherwise take a share of its time, or all of it, before
    // anything was drawn.
    if (m_sketchGlideClockPending && !animation.IsNull() && !animation->IsStopped()) {
      m_sketchGlideClockPending = false;
      animation->StartTimer(0.0, m_sketchGlideSpeed, true, false);
    }
    return;
  }
  if (animation.IsNull()) {
    finishSketchGlide(QStringLiteral("ended"));
    return;
  }
  const occ::handle<Graphic3d_Camera>& start = animation->CameraStart();
  const occ::handle<Graphic3d_Camera>& end = animation->CameraEnd();
  const Graphic3d_Camera& now = *m_view->Camera();
  if (animation->IsStopped()) {
    // At its end, or stopped where it got to by a navigation OCCT handled
    // (a gesture, the 3D mouse).
    const bool atEnd = end.IsNull() || !cameraMovedFrom(cameraPose(*end), now);
    finishSketchGlide(atEnd ? QStringLiteral("ended") : QStringLiteral("stopped where it got to"));
    return;
  }
  if (!start.IsNull() && !end.IsNull() && cameraMovedFrom(cameraPose(*start), now) &&
      cameraMovedFrom(cameraPose(*end), now)) {
    ++m_sketchGlideBetween;
  }
}

void OcctViewer::userNavigated(NavigationAction action) {
  const char* name = action == NavigationAction::Orbit ? "orbit"
                     : action == NavigationAction::Pan ? "pan"
                     : action == NavigationAction::Zoom ? "zoom"
                                                        : nullptr;
  if (name != nullptr) {
    // Live MCP's camera resource names it the user's (mitcad#3224).
    noteCameraCause(CameraCause::Mouse);
    // The user's navigation takes the view over from View › Turntable
    // (mitcad#3249).
    stopTurntable(QStringLiteral("the user's %1").arg(QString::fromLatin1(name)));
    emit viewNavigated(QString::fromLatin1(name));
  }
}

// OCCT exposes orbit acceleration, but its mouse acceleration only affects
// first-person rotation. Pan retains OCCT's picked anchor and projection;
// only the integer delta is scaled, carrying subpixel motion across frames.
void OcctViewer::handlePanning(const occ::handle<V3d_View>& view) {
  const CameraPose before = cameraPose(*view->Camera());
  auto& pan = ChangeInputBuffer(AIS_ViewInputBufferType_GL).Panning;
  if (pan.ToStart) {
    m_panRemainder = {};
  }
  if (!pan.ToPan || m_navigation.panSpeed == 1.0) {
    AIS_ViewController::handlePanning(view);
  } else {
    const auto original = pan.Delta;
    const QPointF scaled = QPointF(pan.Delta.x(), pan.Delta.y()) * m_navigation.panSpeed + m_panRemainder;
    pan.Delta.SetValues(qRound(scaled.x()), qRound(scaled.y()));
    m_panRemainder = scaled - QPointF(pan.Delta.x(), pan.Delta.y());
    AIS_ViewController::handlePanning(view);
    pan.Delta = original;
  }
  if (cameraMovedFrom(before, *view->Camera())) {
    userNavigated(NavigationAction::Pan);
  }
}

// The orbits OCCT applies from the input (a drag the scheme binds to Orbit,
// the trackpad's orbit scroll, the orientation cube's drag): one that moved
// the camera is the user's orbit (mitcad#2369).
void OcctViewer::handleOrbitRotation(const occ::handle<V3d_View>& view, const gp_Pnt& point, bool lockZUp) {
  const CameraPose before = cameraPose(*view->Camera());
  if (!edgeRollOrbit(view, lockZUp) && !styledOrbit(view, point, lockZUp)) {
    AIS_ViewController::handleOrbitRotation(view, point, lockZUp);
  }
  if (cameraMovedFrom(before, *view->Camera())) {
    userNavigated(NavigationAction::Orbit);
  }
}

// Roll near the edge (mitcad#5006, GitHub mitcad/Mitcad#1650): an orbit
// drag of the mouse (any scheme's orbit button, MiddlePanF4's F4, the left
// and the right button, PointerMove's orbit) pressed in the band along the
// view's edges rolls the view about its line of sight through the view's
// centre, the way the pointer goes round that centre, for the whole drag
// (decided as it starts, so also after the cursor wrapped at the screen's
// edge); the zoom, the projection and the target stay. With the Turntable
// orbit style (Z stays up) it orbits as everywhere else, as rollView does
// nothing then. The trackpad's scroll orbit and the orientation cube's drag
// never roll.
bool OcctViewer::edgeRollOrbit(const occ::handle<V3d_View>& view, bool lockZUp) {
  const AIS_ViewInputBuffer& input = InputBuffer(AIS_ViewInputBufferType_GL);
  if (input.OrbitRotation.ToStart) {
    m_edgeRoll.reset();
    int width = 0;
    int height = 0;
    if (view == m_view && !view->Window().IsNull()) {
      view->Window()->Size(width, height);
    }
    const QPointF press(input.OrbitRotation.PointStart.x(), input.OrbitRotation.PointStart.y());
    if (m_navigation.orbitEdgeRoll && !m_navigation.constrainedOrbit() && !lockZUp && m_edgeRollSource &&
        OrbitRoll::inBand(QSizeF(width, height), press)) {
      m_edgeRoll = press;
      qDebug() << "View orbit rolls: pressed near the edge";
      // It turns about the view's centre, not the point under the cursor.
      if (!m_orbitCenter && m_orbitMarkerAt) {
        showOrbitMarker(std::nullopt);
      }
    }
  }
  if (!m_edgeRoll) {
    return false;
  }
  if (!input.OrbitRotation.ToRotate) {
    return true;
  }
  // The pointer's own position: OCCT's target is the press moved by the
  // drag times the orbit speed (refineOrbit).
  const NCollection_Vec2<double> start = input.OrbitRotation.PointStart;
  const double speed = std::max(static_cast<double>(OrbitAcceleration()), 1e-6);
  const NCollection_Vec2<double> to = start + (input.OrbitRotation.PointTo - start) / speed;
  const QPointF at(to.x(), to.y());
  int width = 0;
  int height = 0;
  view->Window()->Size(width, height);
  const double degrees = OrbitRoll::sweptDegrees(QPointF(width / 2.0, height / 2.0), *m_edgeRoll, at);
  m_edgeRoll = at;
  if (degrees == 0.0 || !std::isfinite(degrees)) {
    return true;
  }
  const occ::handle<Graphic3d_Camera>& camera = view->Camera();
  // The up vector turns against the content: a clockwise sweep rolls the
  // view clockwise, as rollView's positive degrees do.
  camera->SetUp(camera->Up().Rotated(gp_Ax1(gp_Pnt(), camera->Direction()), -qDegreesToRadians(degrees)));
  camera->OrthogonalizeUp();
  view->Invalidate();
  return true;
}

// The orbit styles MitCad turns itself (mitcad#5956, GitHub
// mitcad/Mitcad#1845; view/OrbitTurn.hpp): Trackball Classic, Trackball and
// Rounded Arcball turn a mouse orbit drag (any scheme's orbit button,
// MiddlePanF4's F4, the left and the right button, PointerMove's orbit) and
// the trackpad's scroll orbit move by move, about the center OCCT picked as
// the orbit started (Orbit center, a fixed center). The pointer's own
// position is the press moved by the drag divided by the orbit speed
// (refineOrbit); the speed multiplies each step's angle. The orientation
// cube's drag keeps OCCT's orbit (Free, or Turntable with Z up locked).
bool OcctViewer::styledOrbit(const occ::handle<V3d_View>& view, const gp_Pnt& point, bool lockZUp) {
  const AIS_ViewInputBuffer& input = InputBuffer(AIS_ViewInputBufferType_GL);
  if (input.OrbitRotation.ToStart) {
    m_styledOrbitFrom.reset();
  }
  if (lockZUp || m_cubeOrbitSource || !OrbitTurn::turnsItself(m_navigation.orbitStyle) || !ToAllowRotation()) {
    return false;
  }
  const NCollection_Vec2<double> start = input.OrbitRotation.PointStart;
  if (input.OrbitRotation.ToStart) {
    m_styledOrbitCenter = point;
    m_styledOrbitFrom = QPointF(start.x(), start.y());
    view->Invalidate();
  }
  if (!input.OrbitRotation.ToRotate || !m_styledOrbitFrom) {
    return true;
  }
  AbortViewAnimation();
  const double speed = std::max(static_cast<double>(OrbitAcceleration()), 1e-6);
  const NCollection_Vec2<double> to = start + (input.OrbitRotation.PointTo - start) / speed;
  const QPointF at(to.x(), to.y());
  int width = 0;
  int height = 0;
  if (!view->Window().IsNull()) {
    view->Window()->Size(width, height);
  }
  const OrbitTurn::Rotation turn =
      OrbitTurn::step(m_navigation.orbitStyle, QSizeF(width, height), *m_styledOrbitFrom, at, speed);
  m_styledOrbitFrom = at;
  const double radians = turn.radians();
  const OrbitTurn::Vector axis = turn.axis();
  if (!(radians > 0.0) || !std::isfinite(radians)) {
    return true;
  }
  // The view's frame in the model: x the screen's right, y its up, z
  // towards the viewer.
  const occ::handle<Graphic3d_Camera>& camera = view->Camera();
  const gp_Dir back = camera->Direction().Reversed();
  const gp_Dir up = camera->OrthogonalizedUp();
  const gp_Dir right = up.Crossed(back);
  const gp_Vec along = gp_Vec(right) * axis.x + gp_Vec(up) * axis.y + gp_Vec(back) * axis.z;
  if (along.Magnitude() < 1e-12) {
    return true;
  }
  // The model turns by the step: the camera the other way about the center.
  gp_Trsf rotation;
  rotation.SetRotation(gp_Ax1(m_styledOrbitCenter, gp_Dir(along)), -radians);
  camera->Transform(rotation);
  camera->OrthogonalizeUp();
  view->Invalidate();
  return true;
}

// The zooms OCCT applies from the input (the wheel, a drag the scheme binds
// to Zoom, the trackpad's zoom scroll, a pinch): one that moved the camera is
// the user's zoom (mitcad#2369).
void OcctViewer::handleZoom(const occ::handle<V3d_View>& view, const Aspect_ScrollDelta& params, const gp_Pnt* point) {
  const CameraPose before = cameraPose(*view->Camera());
  AIS_ViewController::handleZoom(view, params, point);
  if (cameraMovedFrom(before, *view->Camera())) {
    userNavigated(NavigationAction::Zoom);
  }
}

bool OcctViewer::navigationPress(const QPoint& position, Qt::MouseButton button, Qt::KeyboardModifiers keys) {
  if (button == Qt::LeftButton && isOnOrientationCube(QPointF(position))) {
    return true; // the cube's drag orbits in every scheme
  }
  if (button != Qt::LeftButton && button != Qt::MiddleButton && button != Qt::RightButton) {
    return false;
  }
  const NavigationInput input = button == Qt::LeftButton     ? NavigationInput::LeftButton
                                : button == Qt::MiddleButton ? NavigationInput::MiddleButton
                                                             : NavigationInput::RightButton;
  if (input == NavigationInput::LeftButton && m_orbitKey &&
      navigationAction(m_navigation, input, keys, true) != NavigationAction::None) {
    return true; // F4 held: the left button orbits (MiddlePanF4)
  }
  return navigationAction(m_navigation, input, keys) != NavigationAction::None;
}

bool OcctViewer::UpdateZoom(const Aspect_ScrollDelta& delta) {
  Aspect_ScrollDelta scaled = delta;
  scaled.Delta *= m_navigation.zoomSpeed;
  if (m_pointerMoving && myMouseActiveGesture == AIS_MouseGesture_ZoomVertical) {
    // A drag zoom (mitcad#1867): OCCT zooms in as the pointer goes down the
    // window; here up zooms in and down out, about the same point.
    scaled.Delta = -scaled.Delta;
    // The orientation cube's Zoom control (mitcad#3794): about the middle
    // of the part of the view the cards leave free, where its drag began.
    if (m_cubeNavigate && m_cubeNavigate->action == NavigationAction::Zoom) {
      scaled.Point = devicePixel(m_cubeNavigate->start);
    }
  }
  return AIS_ViewController::UpdateZoom(scaled);
}

// A drag zoom's steps come only from inside this call; the wheel's, the
// trackpad scroll's and the pinch's zoom come from outside it, also while a
// zoom drag is held, and keep their direction.
bool OcctViewer::UpdateMousePosition(const NCollection_Vec2<int>& point, Aspect_VKeyMouse buttons,
                                     Aspect_VKeyFlags modifiers, bool emulated) {
  const QScopedValueRollback<bool> moving(m_pointerMoving, true);
  return AIS_ViewController::UpdateMousePosition(point, buttons, modifiers, emulated);
}

void OcctViewer::setBackground(const QColor& top, const QColor& bottom, bool gradient) {
  // The hidden-line style's faces: the background's middle.
  const QColor paper = QColor::fromRgbF((top.redF() + bottom.redF()) / 2.0f,
                                        (top.greenF() + bottom.greenF()) / 2.0f,
                                        (top.blueF() + bottom.blueF()) / 2.0f);
  // Component Colors' bodies take the palette's values for the new tone
  // (mitcad#3134: an accessible palette's differ by it), below.
  const bool toneChanged = (paper.lightnessF() < 0.5f) != m_backgroundDark;
  if (toneChanged) {
    m_backgroundDark = !m_backgroundDark;
    updateOverlayIcons(); // the buttons over the view
    setViewCubeBackdrop(*m_orientationCube, m_backgroundDark); // the cube's glass
    m_homeButton->setDark(m_backgroundDark);
    if (m_cubeHandle != nullptr) {
      m_cubeHandle->setDark(m_backgroundDark); // the grip's glass (mitcad#3347)
    }
    if (m_cubePan != nullptr && m_cubeZoom != nullptr) {
      m_cubePan->setDark(m_backgroundDark); // the Pan and Zoom controls' (mitcad#3794)
      m_cubeZoom->setDark(m_backgroundDark);
    }
    m_context->Redisplay(m_orientationCube, false);
    restyleSketchEntities();
    // A feature's input lines have a variant for each tone (mitcad#957).
    if (std::any_of(m_shownHighlights.cbegin(), m_shownHighlights.cend(),
                    [](const HighlightDisplay& shown) { return shown.inputLines; })) {
      setHighlights(m_shownHighlights);
    }
    // What the view draws in a status or category colour follows its
    // background, not the widgets' palette (mitcad#1041).
    if (!m_buildOutside.IsNull()) {
      setEdgeStyle(m_buildOutside, viewRole(ColorRole::WarningBorder, m_backgroundDark), 2.0, Aspect_TOL_DASH);
      m_context->Redisplay(m_buildOutside, false);
    }
    recolorPrintOverlay();
    // The uncut stock's grey and edges (mitcad#2552).
    recolorCamUncutStock();
    emit backgroundToneChanged();
  }
  if (paper != m_paper) {
    m_paper = paper;
    if (paperFaces(m_visualStyle) || (toneChanged && m_componentColors)) {
      dropParkedBodies(QStringLiteral("background changed")); // mitcad#5492
      for (auto& [key, entry] : m_bodies) {
        removeBody(entry);
        showBody(entry);
      }
      showInstancedCopies();
    }
    // What is pale outside the active component fades towards the new
    // background (mitcad#420).
    if (!m_inactiveObjects.empty()) {
      applyInactiveGhosts(true);
    }
  }
  m_backgroundTop = top;
  m_backgroundBottom = bottom;
  m_backgroundGradient = gradient;
  applyBackground();
  setGridColors(*m_grid, paper);
  updateGrid(true);
  sceneChanged();
}

void OcctViewer::setGrid(bool shown, double step) {
  m_gridShown = shown;
  m_gridStep = step;
  updateGrid(true);
  // The spacing is logged again once the camera rests (UI tests read it).
  m_loggedGridStep = -1.0;
  cameraMoved();
  sceneChanged();
}

void OcctViewer::setGridUnit(const QString& unit) {
  const QString name = unit.isEmpty() ? QStringLiteral("mm") : unit;
  if (name == m_gridUnit) {
    return;
  }
  m_gridUnit = name;
  updateGrid(true);
  m_loggedGridStep = -1.0; // logged again in the new unit
  cameraMoved();
  sceneChanged();
}

void OcctViewer::setGridPlane(const gp_Ax3& plane) {
  m_gridPlane = plane;
  gp_Trsf placement;
  placement.SetDisplacement(gp_Ax3(), plane);
  m_grid->SetLocalTransformation(placement);
  updateGrid(true);
  sceneChanged();
}

void OcctViewer::setGridOnCurvedFace(bool curved) {
  if (curved == m_gridOnCurvedFace) {
    return;
  }
  m_gridOnCurvedFace = curved;
  // For UI tests (mitcad#1853).
  qDebug().noquote() << (curved ? QStringLiteral("Layout grid not drawn: the sketch lies on a curved face")
                                : QStringLiteral("Layout grid drawn on its plane again"));
  updateGrid(true);
  sceneChanged();
}

double OcctViewer::gridStep() const {
  if (m_gridStep > 0.0) {
    return m_gridStep;
  }
  // Logical pixels, as the screen distances of sketch mode; the series of
  // the design's unit (mitcad#1210).
  return layoutGridStep(height() / m_view->Camera()->ViewDimensions().Y(), m_gridUnit);
}

void OcctViewer::updateGrid(bool force) {
  if (!m_gridShown || m_gridOnCurvedFace || m_flight.on || m_view->Window().IsNull() || showsRenderedImage()) {
    if (m_context->IsDisplayed(m_grid)) {
      m_context->Erase(m_grid, false);
    }
    return;
  }
  const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
  const double perMm = height() / camera->ViewDimensions().Y();
  if (!(perMm > 0.0) || !std::isfinite(perMm)) {
    return;
  }
  LayoutGrid::Lines lines;
  lines.step = gridStep();
  lines.minor = lines.step * perMm >= 4.0; // a fixed step far out: majors only
  lines.major = layoutGridMajor(lines.step, m_gridUnit);
  // The view's middle on the grid plane, in the plane's coordinates.
  gp_Trsf toPlane;
  toPlane.SetTransformation(m_gridPlane);
  const gp_Pnt middle = camera->Center().Transformed(toPlane);
  const double across = std::max(width(), height()) / perMm; // the view's size (mm)
  // Lines reach well past the view (an orbit or a perspective shows more
  // of the plane), and are rebuilt when the view nears their edge.
  const LayoutGrid::Lines& drawn = m_grid->lines();
  const double offset = std::max(std::abs(middle.X() - drawn.centreX), std::abs(middle.Y() - drawn.centreY));
  const double major = lines.step * lines.major;
  const bool rebuild = force || lines.step != drawn.step || lines.minor != drawn.minor || lines.major != drawn.major ||
                       drawn.extent - offset < across ||
                       drawn.extent > std::max(8.0 * across, 2.0 * major);
  if (!rebuild && m_context->IsDisplayed(m_grid)) {
    return;
  }
  lines.centreX = std::round(middle.X() / major) * major;
  lines.centreY = std::round(middle.Y() / major) * major;
  lines.extent = std::ceil(3.0 * across / major) * major;
  m_grid->setLines(lines);
  ++m_gridRebuilds; // a 3D mouse motion's log counts them (mitcad#1023)
  if (m_context->IsDisplayed(m_grid)) {
    m_context->Redisplay(m_grid, false);
  } else {
    m_context->Display(m_grid, 0, -1, false);
  }
  m_view->Invalidate();
}

double OcctViewer::modelPerDevicePixel() const {
  // Model units a device pixel at the camera's target (OCCT's window is
  // the framebuffer, in device pixels).
  double perPixel = 0.0;
  if (!m_view->Window().IsNull()) {
    int width = 0;
    int height = 0;
    m_view->Window()->Size(width, height);
    const double shown = m_view->Camera()->ViewDimensions().Y();
    if (height > 0 && shown > 0.0 && std::isfinite(shown)) {
      perPixel = shown / height;
    }
  }
  return perPixel;
}

double OcctViewer::hiddenDashPeriodNow() {
  const double period = hiddenDashPeriod(modelPerDevicePixel(), m_hiddenDashPeriod, m_hiddenEdgeStyle);
  if (period != m_hiddenDashPeriod) {
    m_hiddenDashPeriod = period;
    qDebug().noquote() << QStringLiteral("View hidden-edge dash period %1 mm").arg(period, 0, 'g', 6);
  }
  return m_hiddenDashPeriod;
}

Quantity_Color OcctViewer::hiddenEdgeColor() const {
  if (m_hiddenEdgeStyle != HiddenEdgeStyle::SolidLine) {
    return kHiddenEdgeColor;
  }
  return viewRole(ColorRole::HiddenEdgeSolid, paperFaces(m_visualStyle) && m_backgroundDark);
}

void OcctViewer::setHiddenEdgeStyle(HiddenEdgeStyle style) {
  if (style == m_hiddenEdgeStyle) {
    return;
  }
  m_hiddenEdgeStyle = style;
  qDebug().noquote() << QStringLiteral("View hidden edge style: %1").arg(hiddenEdgeStyleId(style));
  // A new base period: the kept one is dropped, else a change of style
  // within the zoom's hysteresis would keep the old dashes.
  m_hiddenDashPeriod = 0.0;
  updateHiddenEdgeDashes(true);
}

void OcctViewer::setBodyEdgeLook(const BodyEdgeLook& look) {
  if (look == m_bodyEdgeLook) {
    return;
  }
  m_bodyEdgeLook = look;
  // Every body drawn again with it; those under an edited sketch keep the
  // default look (plainEdgeColor, plainEdgeWidth) and look as before.
  if (!m_bodies.empty()) {
    redrawBodies();
  }
  logBodyEdges();
}

Quantity_Color OcctViewer::plainEdgeColor(const BodyEntry& entry) const {
  if (entry.sketchBackdrop || !m_bodyEdgeLook.color.isValid()) {
    return kEdgeColor;
  }
  return occtColor(m_bodyEdgeLook.color);
}

Quantity_Color OcctViewer::wireEdgeColor(const BodyEntry& entry, const QColor& color, bool componentColors) const {
  // Ignore body appearances in wireframe styles (mitcad#5819): the plain
  // edges' colour whatever the body's appearance, unless View › Component
  // Colors draws the palette or a sketch is edited over the body (its
  // default look, as before).
  if (m_bodyEdgeLook.wireIgnoresAppearance(componentColors, entry.sketchBackdrop)) {
    return plainEdgeColor(entry);
  }
  return wireColor(color, plainEdgeColor(entry));
}

double OcctViewer::plainEdgeWidth(const BodyEntry& entry) const {
  if (entry.sketchBackdrop) {
    return kPlainEdgeWidth;
  }
  return bodyEdgeDevicePixels(m_bodyEdgeLook.width, lineRatio());
}

void OcctViewer::logBodyEdges() {
  // For the UI tests (mitcad#3839): the look the modeling view's plain
  // edges take, and whether the bodies under an edited sketch keep the
  // default one.
  const bool backdrop = std::any_of(m_bodies.begin(), m_bodies.end(),
                                    [](const auto& body) { return body.second.sketchBackdrop; });
  const QString line =
      QStringLiteral("%1 (%2 device px)%3")
          .arg(m_bodyEdgeLook.describe())
          .arg(bodyEdgeDevicePixels(m_bodyEdgeLook.width, lineRatio()))
          .arg(backdrop ? QStringLiteral("; the bodies under the sketch in the default look") : QString());
  if (line != m_loggedBodyEdges) {
    m_loggedBodyEdges = line;
    qDebug().noquote() << QStringLiteral("View body edges: %1").arg(line);
  }
}

void OcctViewer::updateHiddenEdgeDashes(bool restyle) {
  if (!drawsHiddenEdges(m_visualStyle)) {
    return;
  }
  const double period = hiddenDashPeriodNow();
  const Quantity_Color color = hiddenEdgeColor();
  std::size_t bodies = 0;
  std::size_t pieces = 0;
  for (auto& [key, entry] : m_bodies) {
    const occ::handle<HiddenEdgeLines> lines = occ::handle<HiddenEdgeLines>::DownCast(entry.hiddenEdges);
    if (lines.IsNull()) {
      continue;
    }
    if (restyle) {
      setEdgeStyle(lines, color, 1.0);
    }
    if (!lines->setPeriod(period) && !restyle) {
      continue;
    }
    m_context->Redisplay(lines, false);
    ++bodies;
    pieces += lines->pieces();
  }
  // An instanced set's dashes (mitcad#3742): laid once in the shared
  // presentation, which its copies draw.
  for (auto& [look, set] : m_instanceSets) {
    (void)look;
    const occ::handle<HiddenEdgeLines> lines = occ::handle<HiddenEdgeLines>::DownCast(set.hiddenEdges);
    if (lines.IsNull()) {
      continue;
    }
    if (restyle) {
      setEdgeStyle(lines, color, 1.0);
    }
    if (!lines->setPeriod(period) && !restyle) {
      continue;
    }
    // Not displayed itself: its presentation computed again in place.
    lines->SetToUpdate();
    m_context->MainPrsMgr()->Update(lines, AIS_WireFrame);
    bodies += set.copies;
    pieces += lines->pieces();
  }
  if (bodies > 0) {
    m_view->Invalidate();
    // UI tests check that a pan or an orbit lays none again.
    qDebug().noquote() << QStringLiteral("View hidden-edge dashes laid again: %1 bodies, %2 pieces")
                              .arg(bodies)
                              .arg(pieces);
  }
}

void OcctViewer::updateSketchDashes() {
  // A period of kSketchDashPeriodPixels view pixels, in device pixels
  // (mitcad#3076): the same size on the screen at every display scale.
  const double period =
      anchoredDashPeriod(modelPerDevicePixel(), kSketchDashPeriodPixels * lineRatio(), m_sketchDashPeriod);
  if (period == m_sketchDashPeriod) {
    return;
  }
  m_sketchDashPeriod = period;
  qDebug().noquote() << QStringLiteral("View sketch dash period %1 mm").arg(period, 0, 'g', 6);
  // Every patterned sketch line: the curves, their halos, their copies
  // through the bodies and the highlights.
  std::vector<occ::handle<SketchDashLines>> relayed;
  const auto relay = [this, period, &relayed](const occ::handle<AIS_Shape>& object) {
    const occ::handle<SketchDashLines> dashed = occ::handle<SketchDashLines>::DownCast(object);
    if (dashed.IsNull() || !dashed->setPeriod(period)) {
      return;
    }
    if (m_context->IsDisplayed(dashed)) {
      m_context->Redisplay(dashed, false); // its presentation: a halo's, a highlight's
    }
    // A shown entity's pieces, or its copy's through the bodies, taken for
    // its batch (mitcad#5257).
    dashed->redraw();
    relayed.push_back(dashed);
  };
  for (const occ::handle<AIS_Shape>& object : m_sketchEntities) {
    relay(object);
  }
  for (const auto& [object, through] : m_sketchEntityThrough) {
    relay(through);
  }
  // The style each curve's copy was given now has this period
  // (mitcad#5335): a refresh that keeps the entities finds it unchanged and
  // does not compute the copy again. Sketch mode's entry gave every copy
  // its style again and so hid the stale period; it now updates only the
  // copies whose drawing changes.
  for (auto& [object, style] : m_sketchThroughStyles) {
    if (style.image == nullptr) {
      style.period = period;
    }
  }
  for (const auto& [object, halo] : m_sketchEntityHalos) {
    relay(halo);
  }
  for (const occ::handle<AIS_Shape>& object : m_highlights) {
    relay(object);
  }
  // The batched lines' pieces are laid when their batches are computed
  // (on all cores, mitcad#5257): now, so that the count is of the new ones.
  if (m_sketchBatches) {
    m_sketchBatches->update();
  }
  const std::size_t lines = relayed.size();
  std::size_t pieces = 0;
  for (const occ::handle<SketchDashLines>& dashed : relayed) {
    pieces += dashed->pieces();
  }
  if (lines > 0) {
    m_view->Invalidate();
    // UI tests check that a pan or an orbit lays none again.
    qDebug().noquote() << QStringLiteral("View sketch dashes laid again: %1 lines, %2 pieces").arg(lines).arg(pieces);
  }
}

void OcctViewer::setSectionCaps(const std::vector<SectionCap>& caps, const gp_Ax3& plane) {
  for (const occ::handle<AIS_Shape>& object : m_sectionCaps) {
    m_context->Remove(object, false);
  }
  for (const occ::handle<AIS_Shape>& object : m_sectionHatches) {
    m_context->Remove(object, false);
  }
  m_sectionCaps.clear();
  m_sectionHatches.clear();
  m_sectionLook.clear();
  // The selection's copies through the bodies keep what the cut keeps
  // (mitcad#1956): the side against the plane's normal, and the plane
  // itself with a hundredth of a millimetre to spare (a selected face
  // that the cut left on it). OCCT clips what lies against a clip plane's
  // normal, so the plane is turned round. No caps: nothing is cut.
  occ::handle<Graphic3d_ClipPlane> clip;
  if (!caps.empty()) {
    const gp_Dir normal = plane.Direction();
    const gp_Pnt origin = plane.Location().Translated(gp_Vec(normal) * 0.01);
    clip = new Graphic3d_ClipPlane(gp_Pln(origin, normal.Reversed()));
  }
  const bool clipChanged = clip.IsNull() != m_sectionClip.IsNull() ||
                           (!clip.IsNull() && !clip->GetEquation().IsEqual(m_sectionClip->GetEquation()));
  if (clipChanged) {
    m_sectionClip = clip;
    if (!m_shownHighlights.empty()) {
      setHighlights(m_shownHighlights);
    }
  }
  for (std::size_t i = 0; i < caps.size(); ++i) {
    if (caps[i].faces.IsNull()) {
      continue;
    }
    const QColor color = caps[i].color.isValid() ? caps[i].color : kCapColor;
    const QColor hatchColor = capHatchColor(color);
    // The components' caps hatch in turn at 45 and 135 degrees, as drawings do.
    const bool mirrored = i % 2 == 1;
    occ::handle<AIS_Shape> object = new AIS_Shape(caps[i].faces);
    // The clips' faces, meshed with the clips (a section round's on its
    // worker, Hide Above Sketch's here): drawn from those meshes, never
    // meshed again here on the UI thread (mitcad#4530). A face left without
    // a triangulation beside them is one the mesher failed on or gave up
    // on, and is not drawn. Caps never meshed are meshed by their
    // presentation, as before.
    if (hasAnyTriangulation(caps[i].faces)) {
      object->Attributes()->SetAutoTriangulation(false);
    }
    object->SetColor(occtColor(color));
    // In the colour itself, as the timeline shows it: light does not darken
    // it (a cap facing away from the light would hide its hatch).
    object->SetMaterial(flatMaterial(0.0f));
    // Over the clipped body's own face on the plane (the same triangles),
    // under a sketch's curves, points and profiles on it (Hide Above
    // Sketch): just behind the plane, not in front of it (mitcad#784; see
    // kSectionOffsetFactor).
    object->Attributes()->ShadingAspect()->Aspect()->SetPolygonOffsets(Aspect_POM_Fill, kSectionOffsetFactor,
                                                                       kSectionCapOffsetUnits);
    const occ::handle<Prs3d_Drawer>& drawer = object->Attributes();
    drawer->SetFaceBoundaryDraw(true);
    drawer->SetFaceBoundaryAspect(new Prs3d_LineAspect(kEdgeColor, Aspect_TOL_SOLID, 1.5));
    m_context->Display(object, AIS_Shaded, -1, false);
    m_sectionCaps.push_back(object);
    int lines = 0;
    // In the plane itself (mitcad#2146): no lift towards the eye, which
    // stood the lines visibly off the caps when the view was zoomed in on
    // part of the cut. They win over the caps' fill without it: the caps
    // lie just behind the plane by their polygon offset (which does not
    // move lines), the clipped bodies' faces further back, and the hatch is
    // drawn in the layer of the edges in sight, after the caps' layer.
    const TopoDS_Shape hatch =
        caps[i].hatch ? *caps[i].hatch : sectionHatch(caps[i].faces, plane, mirrored, caps[i].hatchSpacing);
    if (!hatch.IsNull()) {
      for (TopExp_Explorer edges(hatch, TopAbs_EDGE); edges.More(); edges.Next()) {
        ++lines;
      }
      occ::handle<AIS_Shape> hatchObject = new AIS_Shape(hatch);
      setEdgeStyle(hatchObject, occtColor(hatchColor), kHatchWidth);
      // The layer of the edges in sight: after the caps' own layer, against
      // their depth.
      m_context->SetZLayer(hatchObject, m_edgeLayer);
      m_context->Display(hatchObject, AIS_WireFrame, -1, false);
      m_sectionHatches.push_back(hatchObject);
    }
    // For UI tests: the hatch's largest distance from the plane (mm), 0
    // when it lies in it, and the spacing of its lines (mitcad#5023: the
    // same in every group; 0 for the group's own caps' size).
    m_sectionLook.append(QStringLiteral("%1 hatch %2 at %3 deg, %4 lines, %5 mm off the plane, %6 mm apart")
                             .arg(color.name(), hatchColor.name())
                             .arg(mirrored ? 135 : 45)
                             .arg(lines)
                             .arg(sectionHatchPlaneDistance(hatch, plane), 0, 'f', 6)
                             .arg(caps[i].hatchSpacing, 0, 'f', 4));
  }
  logSectionCaps();
  sceneChanged();
}

// For UI tests: what the caps look like, when it changes (a new cut or a
// new visual style).
void OcctViewer::logSectionCaps() {
  if (m_sectionLook.isEmpty()) {
    m_loggedSectionLook.clear();
    return;
  }
  const char* style = "Shaded";
  switch (m_visualStyle) {
  case VisualStyle::Shaded:
    break;
  case VisualStyle::ShadedVisibleEdges:
    style = "Shaded with Visible Edges Only";
    break;
  case VisualStyle::ShadedHiddenEdges:
    style = "Shaded with Hidden Edges";
    break;
  case VisualStyle::Wireframe:
    style = "Wireframe";
    break;
  case VisualStyle::WireframeHiddenEdges:
    style = "Wireframe with Hidden Edges";
    break;
  case VisualStyle::WireframeVisibleEdges:
    style = "Wireframe with Visible Edges Only";
    break;
  case VisualStyle::Translucent:
    style = "Translucent";
    break;
  case VisualStyle::ShadedHiddenEdgesOnHover:
    style = "Shaded with Hidden Edges on Hover";
    break;
  }
  const QString logged = QStringLiteral("Section caps: %1 colour(s) [%2] in %3, bodies in %4 colours")
                             .arg(m_sectionLook.size())
                             .arg(m_sectionLook.join(QStringLiteral("; ")), QString::fromLatin1(style),
                                  m_componentColors ? QStringLiteral("component") : QStringLiteral("appearance"));
  if (logged != m_loggedSectionLook) {
    m_loggedSectionLook = logged;
    qDebug().noquote() << logged;
  }
}

void OcctViewer::setThreads(const TopoDS_Shape& rings) {
  if (!m_threads.IsNull()) {
    m_context->Remove(m_threads, false);
    m_threads.Nullify();
  }
  if (!rings.IsNull()) {
    m_threads = new AIS_Shape(rings);
    setEdgeStyle(m_threads, kThreadColor, 1.0);
    m_context->Display(m_threads, AIS_WireFrame, -1, false);
  }
  sceneChanged();
}

void OcctViewer::setFlatForms(const TopoDS_Shape& lines) {
  if (!m_flatForms.IsNull()) {
    m_context->Remove(m_flatForms, false);
    m_flatForms.Nullify();
  }
  if (!lines.IsNull()) {
    // Cosmetic lines on a body, as a thread's rings are.
    m_flatForms = new AIS_Shape(lines);
    setEdgeStyle(m_flatForms, kThreadColor, 1.5);
    m_context->Display(m_flatForms, AIS_WireFrame, -1, false);
  }
  sceneChanged();
}

void OcctViewer::setBuildVolume(const TopoDS_Shape& frame, const TopoDS_Shape& outside) {
  for (occ::handle<AIS_Shape>* shown : {&m_buildFrame, &m_buildOutside}) {
    if (!shown->IsNull()) {
      m_context->Remove(*shown, false);
      shown->Nullify();
    }
  }
  if (!frame.IsNull()) {
    m_buildFrame = new AIS_Shape(frame);
    setEdgeStyle(m_buildFrame, kBuildVolumeColor, 1.5);
    m_context->Display(m_buildFrame, AIS_WireFrame, -1, false);
  }
  if (!outside.IsNull()) {
    m_buildOutside = new AIS_Shape(outside);
    // A warning (outside the volume): its colour for the view's
    // background, not the widgets' palette (mitcad#1041).
    setEdgeStyle(m_buildOutside, viewRole(ColorRole::WarningBorder, m_backgroundDark), 2.0, Aspect_TOL_DASH);
    m_context->Display(m_buildOutside, AIS_WireFrame, -1, false);
  }
  sceneChanged();
}

void OcctViewer::setPlateView(const TopoDS_Shape& bed, const TopoDS_Shape& bodies) {
  for (occ::handle<AIS_Shape>* shown : {&m_plateBed, &m_plateBodies}) {
    if (!shown->IsNull()) {
      m_context->Remove(*shown, false);
      shown->Nullify();
    }
  }
  if (!bed.IsNull()) {
    m_plateBed = new AIS_Shape(bed);
    setEdgeStyle(m_plateBed, viewRole(ColorRole::PrintBed, m_backgroundDark), 2.0);
    m_context->Display(m_plateBed, AIS_WireFrame, -1, false);
  }
  if (!bodies.IsNull()) {
    // The bodies' own triangulations (the shapes are moved, not copied):
    // never meshed again here. Bodies no job meshed (hidden ones) are drawn
    // through a copy meshed by its presentation, never meshed themselves
    // here: the model's threads read them (drawWithoutMeshing, mitcad#1553).
    const bool meshed = hasAnyTriangulation(bodies);
    m_plateBodies = new AIS_Shape(meshed ? bodies : BRepBuilderAPI_Copy(bodies, false, false).Shape());
    if (meshed) {
      m_plateBodies->Attributes()->SetAutoTriangulation(false);
    }
    m_plateBodies->SetColor(viewRole(ColorRole::Body, m_backgroundDark));
    setBodyHighlight(m_plateBodies); // as the bodies' (mitcad#4846)
    m_context->Display(m_plateBodies, AIS_Shaded, -1, false);
  }
  sceneChanged();
}

QPoint OcctViewer::toWidget(const gp_Pnt& point) const {
  if (m_view->Window().IsNull()) {
    return QPoint(); // not shown yet
  }
  int x = 0;
  int y = 0;
  m_view->Convert(point.X(), point.Y(), point.Z(), x, y);
  const qreal ratio = devicePixelRatioF();
  return QPoint(qRound(x / ratio), qRound(y / ratio));
}

QPointF OcctViewer::toWidgetF(const gp_Pnt& point) const {
  // Normalized device coordinates of the camera, -1 to 1 across the view.
  const gp_Pnt ndc = m_view->Camera()->Project(point);
  return QPointF((ndc.X() + 1.0) * 0.5 * width(), (1.0 - ndc.Y()) * 0.5 * height());
}

std::vector<gp_Pnt> OcctViewer::cornerPlanePickCandidates(const gp_Pnt& origin, const gp_Dir& normal,
                                                           double size) const {
  // The two model axes in the plane, each its positive way: the square
  // spans them from the origin (OriginStyle::Corner).
  std::vector<gp_XYZ> axes;
  for (const gp_Dir axis : {gp::DX(), gp::DY(), gp::DZ()}) {
    if (std::abs(axis.Dot(normal)) <= 0.5) {
      axes.push_back(axis.XYZ());
    }
  }
  std::vector<gp_Pnt> candidates;
  if (axes.size() != 2 || !(size > 0.0)) {
    candidates.push_back(origin);
    return candidates;
  }
  // The other two origin squares, each over one of this plane's axes and
  // the third axis. Unlike the Centred style's, the Corner squares do not
  // lie behind one another towards the eye: seen from the front right and
  // above, XZ's square stands in front of half of XY's and of YZ's, and a
  // click there picks XZ. A point is tried only where the line from it to
  // the eye meets neither of them (with a margin of a tenth of the side,
  // which keeps it off their edges and the axes on them).
  const gp_XYZ third = axes[0].Crossed(axes[1]);
  const gp_XYZ apart(std::abs(third.X()), std::abs(third.Y()), std::abs(third.Z()));
  const std::array<std::array<gp_XYZ, 2>, 2> others{{{axes[0], apart}, {axes[1], apart}}};
  const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
  const bool orthographic = camera->IsOrthographic();
  const gp_XYZ eye = camera->Eye().XYZ();
  const gp_XYZ toward = camera->Direction().Reversed().XYZ();
  const double margin = 0.1 * size;
  const auto covered = [&](const gp_XYZ& point) {
    gp_XYZ ray = orthographic ? toward : eye - point;
    if (ray.Modulus() < 1e-12) {
      return false;
    }
    ray.Normalize();
    for (const auto& square : others) {
      const gp_XYZ normalOf = square[0].Crossed(square[1]);
      const double along = ray.Dot(normalOf);
      if (std::abs(along) < 1e-12) {
        continue; // seen edge-on: covers nothing
      }
      const double t = (origin.XYZ() - point).Dot(normalOf) / along;
      if (t <= 1e-9 * size || (!orthographic && t >= (eye - point).Modulus())) {
        continue; // behind the point, or behind the eye
      }
      const gp_XYZ hit = point + ray * t - origin.XYZ();
      const double u = hit.Dot(square[0]);
      const double v = hit.Dot(square[1]);
      if (u >= -margin && u <= size + margin && v >= -margin && v <= size + margin) {
        return true;
      }
    }
    return false;
  };
  // Fractions of the side along each axis, the middle first, then outwards;
  // those in sight before those another square covers.
  const double fractions[] = {0.5, 0.4, 0.6, 0.3, 0.7, 0.25, 0.75, 0.2, 0.8, 0.15, 0.85};
  struct Place {
    gp_Pnt point;
    double off; // from the square's middle, in sides
    bool hidden;
  };
  std::vector<Place> places;
  for (const double a : fractions) {
    for (const double b : fractions) {
      const gp_XYZ point = origin.XYZ() + axes[0] * (size * a) + axes[1] * (size * b);
      places.push_back({gp_Pnt(point), std::hypot(a - 0.5, b - 0.5), covered(point)});
    }
  }
  std::stable_sort(places.begin(), places.end(), [](const Place& p, const Place& q) {
    return p.hidden != q.hidden ? !p.hidden : p.off < q.off;
  });
  for (const Place& place : places) {
    candidates.push_back(place.point);
  }
  return candidates;
}

gp_Pnt OcctViewer::planePickPoint(const gp_Pnt& origin, const gp_Dir& normal, double size, bool corner) const {
  // Towards the eye, a third of the size or less when that is outside the
  // view (a zoomed-in view); inside the view and not on the orientation cube in
  // its upper right corner. A Corner style's square: from its middle on.
  const std::vector<gp_Pnt> candidates =
      corner ? cornerPlanePickCandidates(origin, normal, size) : planePickCandidates(origin, normal, size);
  const QRectF inside = QRectF(rect()).adjusted(12, 12, -12, -12);
  const QRectF cube = cubeArea();
  for (std::size_t i = 0; i < 6 && i < candidates.size(); ++i) {
    const QPointF at = toWidgetF(candidates[i]);
    if (inside.contains(at) && !cube.contains(at) && !isCovered(at)) {
      return candidates[i];
    }
  }
  return candidates[std::min<std::size_t>(5, candidates.size() - 1)];
}

std::vector<gp_Pnt> OcctViewer::planePickCandidates(const gp_Pnt& origin, const gp_Dir& normal, double size,
                                                     bool offDiagonals) const {
  // In the plane, step along the two model axes that lie in it, each
  // towards the eye: other planes through the origin then lie behind the
  // point. A third of the size, or less; then the other quarters.
  const gp_Dir eye = m_view->Camera()->Direction().Reversed();
  std::vector<gp_XYZ> axes;
  gp_XYZ toward(0, 0, 0);
  for (const gp_Dir axis : {gp::DX(), gp::DY(), gp::DZ()}) {
    if (std::abs(axis.Dot(normal)) > 0.5) {
      continue;
    }
    const gp_XYZ step = axis.XYZ() * (eye.Dot(axis) >= 0 ? 1.0 : -1.0);
    axes.push_back(step);
    toward += step;
  }
  std::vector<gp_XYZ> directions = {toward};
  if (axes.size() == 2 && offDiagonals) {
    // Towards the eye, nearer one axis than the other: in an isometric view
    // the diagonal towards the eye lies along the third axis's image.
    directions = {axes[0] + axes[1] * 0.5, axes[0] * 0.5 + axes[1], axes[0] - axes[1] * 0.5,
                  axes[1] - axes[0] * 0.5};
  } else if (axes.size() == 2) {
    directions.push_back(axes[0] - axes[1]);
    directions.push_back(axes[1] - axes[0]);
    directions.push_back(toward * -1.0);
  }
  std::vector<gp_Pnt> candidates;
  const QRectF inside = QRectF(rect()).adjusted(12, 12, -12, -12);
  const QRectF cube = cubeArea();
  for (const gp_XYZ& direction : directions) {
    for (const double fraction : {1.0 / 3.0, 0.25, 0.18, 0.12, 0.08, 0.05}) {
      const gp_Pnt candidate(origin.XYZ() + direction * (size * fraction));
      // Those off the diagonals only where a click reaches the plane, not
      // the orientation cube.
      const QPointF at = toWidgetF(candidate);
      if (offDiagonals && (!inside.contains(at) || cube.contains(at))) {
        continue;
      }
      candidates.push_back(candidate);
    }
  }
  return candidates;
}

gp_Dir OcctViewer::viewUp() const { return m_view->Camera()->Up(); }

gp_Dir OcctViewer::viewDirection() const { return m_view->Camera()->Direction(); }

std::optional<SelectionItem> OcctViewer::itemAt(const QPointF& position) {
  if (m_view->Window().IsNull() || !QRectF(rect()).contains(position)) {
    return std::nullopt;
  }
  // Without MoveTo's highlight, which was made only to be cleared below, and
  // each owner tested once (mitcad#5721).
  const PixelAccepts pixel(this);
  const occ::handle<SelectMgr_EntityOwner> owner = detectQuietly(toDevicePixels(position));
  std::optional<SelectionItem> item;
  if (!owner.IsNull() && owner->Selectable() != m_orientationCube && accepts(owner)) {
    item = itemFor(owner);
    if (item) {
      item->at = pickedPoint(owner);
    }
  }
  m_context->ClearDetected(false);
  return item;
}

std::vector<SelectionItem> OcctViewer::itemsAt(const QPointF& position,
                                               const std::function<bool(const SelectionItem&)>& wanted) {
  std::vector<SelectionItem> items;
  if (m_view->Window().IsNull() || !QRectF(rect()).contains(position) || isCovered(position)) {
    return items;
  }
  // What MoveTo would detect, in its order: every owner the context's
  // filters take (mitcad#5721). Without its highlight of the first, made
  // only to be cleared below, and each owner tested once, though the filter,
  // this list and the faces, which ask of the edges beside them, all ask.
  const PixelAccepts accepted(this);
  const NCollection_Vec2<int> pixel = toDevicePixels(position);
  const occ::handle<StdSelect_ViewerSelector3d>& selector = m_context->MainSelector();
  selector->Pick(pixel.x(), pixel.y(), m_view);
  const occ::handle<SelectMgr_AndOrFilter>& filters = m_context->GlobalFilter();
  for (int rank = 1; rank <= selector->NbPicked(); ++rank) {
    const occ::handle<SelectMgr_EntityOwner> owner = selector->Picked(rank);
    if (owner.IsNull() || (!filters.IsNull() && !filters->IsOk(owner))) {
      continue;
    }
    if (owner->Selectable() != m_orientationCube && accepts(owner)) {
      if (auto item = itemFor(owner)) {
        items.push_back(*item);
        if (items.size() == 1 && wanted && !wanted(items.front())) {
          break;
        }
      }
    }
  }
  m_context->ClearDetected(false);
  return items;
}

bool OcctViewer::claimsClick(const QPointF& position) {
  // Precise targets: what a click there picks before an area (a face, a
  // plane, a body, a profile) under it.
  const auto precise = [](const SelectionItem& item) {
    return item.kind == SelectKind::Edge || item.kind == SelectKind::Vertex || item.kind == SelectKind::SketchCurve ||
           item.kind == SelectKind::SketchPoint || item.kind == SelectKind::Axis || item.kind == SelectKind::Point;
  };
  const std::vector<SelectionItem> picked = itemsAt(position);
  bool claimed = std::any_of(picked.begin(), picked.end(), precise);
  if (!claimed) {
    // A body edge or vertex the finer test refuses: the view's all the
    // same, so that the filter's rules (behind faces, Shift) decide there.
    m_untestedPicks = true;
    const std::vector<SelectionItem> under = itemsAt(position);
    m_untestedPicks = false;
    claimed = std::any_of(under.begin(), under.end(), [](const SelectionItem& item) {
      return item.kind == SelectKind::Edge || item.kind == SelectKind::Vertex;
    });
  }
  ResetPreviousMoveTo(); // the hover picks again as before
  return claimed;
}

std::optional<SelectionItem> OcctViewer::takeRefusedClick() {
  if (!m_clickPickedNothing || !m_pickTest) {
    return std::nullopt;
  }
  m_clickPickedNothing = false;
  return untestedClickItem();
}

bool OcctViewer::emptySpaceAt(const QPointF& position) {
  if (isCovered(position)) {
    return false;
  }
  return !modelPointAt(toDevicePixels(position)).has_value();
}

std::optional<SelectionItem> OcctViewer::untestedClickItem() {
  if (!m_pickTest) {
    return std::nullopt;
  }
  // What the click would have taken without the finer test: the first item
  // under it of the filter's kinds.
  m_untestedPicks = true;
  std::optional<SelectionItem> item = isCovered(m_clickPosition) ? std::nullopt : itemAt(m_clickPosition);
  m_untestedPicks = false;
  ResetPreviousMoveTo(); // the hover picks again with the test
  return item;
}

std::vector<std::pair<SelectionItem, QPoint>>
OcctViewer::refusedPickPoints(SelectFilter kinds, const PlaceWanted& wanted,
                              std::vector<std::pair<SelectionItem, QPoint>>* takenOut) {
  if (!pickPointsReady()) return {};
  // The two searches in a view that stands still (mitcad#5772): the
  // owners the selector found under each pixel in the first are tried
  // again in the second, without the input's test, instead of picking
  // there again (detectQuietly()).
  using PixelOwners = std::map<std::pair<int, int>, std::vector<occ::handle<SelectMgr_EntityOwner>>>;
  PixelOwners owners;
  struct OwnersEnd {
    OcctViewer* viewer;
    PixelOwners* before;
    ~OwnersEnd() {
      viewer->m_pixelOwners = before;
      viewer->m_untestedPicks = false;
    }
  } ownersEnd{this, m_pixelOwners};
  m_pixelOwners = &owners;
  const std::vector<std::pair<SelectionItem, QPoint>> taken = pickPoints(kinds, wanted);
  m_untestedPicks = true;
  std::vector<std::pair<SelectionItem, QPoint>> all = pickPoints(kinds, wanted);
  m_untestedPicks = false;
  m_pixelOwners = ownersEnd.before;
  ResetPreviousMoveTo();
  if (takenOut != nullptr) {
    *takenOut = taken;
  }
  // The taken ones looked up by their item, not compared with each
  // (mitcad#5736: thousands of items on a large assembly, each compared
  // with thousands).
  QSet<SelectionItem> accepted;
  accepted.reserve(static_cast<qsizetype>(taken.size()));
  for (const auto& entry : taken) {
    accepted.insert(entry.first);
  }
  std::vector<std::pair<SelectionItem, QPoint>> refused;
  for (const auto& entry : all) {
    if (!accepted.contains(entry.first)) {
      refused.push_back(entry);
    }
  }
  return refused;
}

OcctViewer::PlaceWanted OcctViewer::loggedPlacesWanted() {
  const QString pattern = loggedPlacesPattern();
  if (pattern.isEmpty()) {
    return {};
  }
  const QRegularExpression expression(pattern);
  if (!expression.isValid()) {
    qWarning().noquote() << QStringLiteral("MITCAD_LOG_PICKS_ONLY is no valid regular expression: %1")
                                .arg(expression.errorString());
    return {};
  }
  // The lines MainWindow::logPickPlaces logs for the item, up to " at ".
  return [expression](const SelectionItem& item) {
    const QString kind = SelectionItem::kindName(item.kind);
    if (expression.match(QStringLiteral("Pick %1 %2/%3 at ").arg(kind, item.owner, item.name)).hasMatch()) {
      return true;
    }
    if (item.occurrence.isEmpty()) {
      return false;
    }
    const QString line =
        QStringLiteral("Pick occurrence %1 %2/%3 in %4 at ").arg(kind, item.owner, item.name, item.occurrence);
    return expression.match(line).hasMatch();
  };
}

QString OcctViewer::loggedPlacesPattern() { return qEnvironmentVariable("MITCAD_LOG_PICKS_ONLY"); }

Selection OcctViewer::shownItems(SelectFilter kinds, bool asPicked) const {
  Selection items;
  if (m_pickingSuspended) {
    return items; // the model's job owns the document's shapes
  }
  // As a window takes them: the filter's own kinds, not those Shift widens
  // it to (activeKinds), and each item by the finer test.
  const SelectFilter wanted = asPicked ? kinds & m_filter : kinds;
  if (wanted == SelectFilter()) {
    return items;
  }
  const auto passes = [this, asPicked](const SelectionItem& item) {
    // As picked, a body or a sketch whose Selectable is off is not taken
    // (mitcad#3244).
    if (asPicked && unselectable(item)) {
      return false;
    }
    if (!asPicked || !m_pickTest) {
      return true;
    }
    PickCase how;
    how.window = true;
    if (item.kind == SelectKind::Edge) {
      // In sight or behind faces, as the view turns: either part counts.
      how.sight = [] { return EdgeSight::Both; };
    }
    return m_pickTest(item, how);
  };
  // The objects the view shows and picks, in a fixed order: a map by the
  // objects' addresses would order them differently every run.
  std::vector<const PickInfo*> shown;
  for (const auto& [object, info] : m_pickInfo) {
    if (info.highlight || object == nullptr) {
      continue; // a selection's own highlight: its items are its body's
    }
    const occ::handle<AIS_InteractiveObject> handle(const_cast<AIS_InteractiveObject*>(object));
    if (m_context->IsDisplayed(handle)) {
      shown.push_back(&info);
    }
  }
  std::sort(shown.begin(), shown.end(), [](const PickInfo* a, const PickInfo* b) {
    return std::tie(a->item.occurrence, a->item.owner, a->item.name) <
           std::tie(b->item.occurrence, b->item.owner, b->item.name);
  });
  QSet<SelectionItem> taken;
  const auto take = [&](const SelectionItem& item) {
    if (wanted.testFlag(item.kind) && !taken.contains(item) && passes(item)) {
      taken.insert(item);
      items.append(item);
    }
  };
  for (const PickInfo* info : shown) {
    if (!info->body) {
      take(info->item); // a sketch curve or point, a profile, a datum
      continue;
    }
    const geometry::Shape& body = *info->body;
    take(info->item); // the body itself
    if (wanted.testFlag(SelectKind::Face)) {
      for (int i = 0; i < body.face_count(); ++i) {
        const geometry::NameList& names = body.names_of_face(body.face(i));
        if (!names.empty()) {
          SelectionItem face = info->item;
          face.kind = SelectKind::Face;
          face.name = QString::fromStdString(names.front());
          face.geometry = surfaceType(body.face(i));
          take(face);
        }
      }
    }
    if (wanted.testFlag(SelectKind::Edge)) {
      for (int i = 0; i < body.edge_count(); ++i) {
        // A free edge of a surface body has no name of its own: nothing
        // refers to it outside an input that takes openings.
        if (const auto name = body.name_of_edge(body.edge(i))) {
          SelectionItem edge = info->item;
          edge.kind = SelectKind::Edge;
          edge.name = QString::fromStdString(*name);
          edge.geometry = curveType(body.edge(i));
          take(edge);
        }
      }
    }
    if (wanted.testFlag(SelectKind::Vertex)) {
      for (int i = 0; i < body.vertex_count(); ++i) {
        if (const auto name = body.name_of_vertex(body.vertex(i))) {
          SelectionItem vertex = info->item;
          vertex.kind = SelectKind::Vertex;
          vertex.name = QString::fromStdString(*name);
          vertex.geometry = QStringLiteral("point");
          take(vertex);
        }
      }
    }
  }
  return items;
}

void OcctViewer::sceneChanged() {
  if (m_view.IsNull()) {
    return; // still being constructed
  }
  // The sketch batches whose entities changed (mitcad#5257), before the
  // shadows below and the frame read the scene.
  syncSketchBatches();
  m_view->Invalidate(); // a cached frame is no longer valid
  refreshBrowserHover(); // a body of a browser row's drawn anew (mitcad#1022)
  refreshSelectionShadows(); // a selected body's likewise (mitcad#1631)
  requestFrame();
}

void OcctViewer::syncSketchBatches() {
  if (!m_sketchBatches) {
    return;
  }
  QElapsedTimer clock;
  clock.start();
  if (m_sketchBatches->update()) {
    if (!m_view.IsNull()) {
      m_view->Invalidate(); // a batch drawn anew: not the frame kept
    }
    if (timingLogged()) {
      // Where a dense drawing's time goes (mitcad#5257).
      qDebug().noquote() << QStringLiteral("Timing sketch batches: %1 ms, %2 members taken again, %3 batches computed")
                                .arg(static_cast<double>(clock.nsecsElapsed()) / 1.0e6, 0, 'f', 2)
                                .arg(static_cast<qulonglong>(m_sketchBatches->lastPrepared()))
                                .arg(static_cast<qulonglong>(m_sketchBatches->lastComputed()));
    }
  }
  // For UI tests (mitcad#5257): how many view objects draw the sketch
  // entities and their copies through the bodies, which were one object
  // each; when that changed (a fit may have computed the batches).
  const std::pair<std::size_t, std::size_t> counts(m_sketchBatches->objects(), m_sketchBatches->members());
  if (counts == m_loggedSketchBatches) {
    return;
  }
  m_loggedSketchBatches = counts;
  qDebug().noquote() << QStringLiteral("View sketch batches: %1 batch objects draw %2 entities and copies")
                            .arg(static_cast<qulonglong>(counts.first))
                            .arg(static_cast<qulonglong>(counts.second));
}

void OcctViewer::setDocumentVisible(bool visible) {
  if (m_documentVisible == visible) return;
  if (!visible) {
    stopTurntable(QStringLiteral("the view was hidden")); // another design's tab (mitcad#3249)
  }
  m_documentVisible = visible;
  if (!visible) {
    cancelPointerInteraction();
    closePickList(QStringLiteral("view hidden"));
    m_navigationTimer->stop();
    m_scrollTimer->stop();
    m_restTimer->stop();
    cancelLiveResize();
  } else {
    // Shown again, as its design's tab is chosen (mitcad#2471): a view
    // hidden in its tab is not resized with the window and follows it
    // only now. Its place, and once a frame is drawn and the view rests
    // its sizes (logViewSizes) and the camera's rest (cameraRested: the
    // datums' pick places), are logged anew, also when its size stayed:
    // the lines logged last may be another design's view.
    logViewArea();
    m_sizesToCheck = true;
    m_restedView.clear();
    updateNavigation();
    requestFrame();
  }
  qInfo().noquote() << QStringLiteral("Document viewer %1: %2, frames %3")
                           .arg(objectName(), visible ? QStringLiteral("visible") : QStringLiteral("hidden"))
                           .arg(m_framesDrawn);
  emit documentVisibilityChanged(visible);
}

void OcctViewer::setVisible(bool visible) {
  // An offscreen Qt plugin cannot compose QOpenGLWidget textures. Keep
  // the CPU scene/model alive for controls, but never expose its surface.
  QOpenGLWidget::setVisible(visible && !headlessUiTest());
}

void OcctViewer::requestFrame() {
  if (headlessUiTest()) return;
  if (!m_documentVisible) return;
  // Lost until MitCad restarts (mitcad#5587): no frame is asked for.
  if (m_glLostForGood) return;
  if (BusyTurns::active()) {
    // A long step lets the event loop turn (an open, mitcad#5372): no
    // half-drawn scene in its turns; the frame once it has ended.
    BusyTurns::afterScope(this, QStringLiteral("frame"), [this] { requestFrame(); });
    return;
  }
  update();
  const QWindow* handle = window()->windowHandle();
  if (m_directFrameQueued || handle == nullptr || handle->isExposed() || !isVisible() ||
      window()->isMinimized()) {
    return;
  }
  m_directFrameQueued = true;
  QTimer::singleShot(0, this, [this] {
    m_directFrameQueued = false;
    const QWindow* now = window()->windowHandle();
    if (now != nullptr && !now->isExposed() && isVisible()) {
      grabFramebuffer(); // renders through paintGL()
    }
  });
}

// ---------------------------------------------------------------------------
// OpenGL

namespace {

// MITCAD_TEST_GL_FAILURE (tests only, mitcad#2125): `init` makes a view's
// first attach see a context whose driver answers no GL version, as after a
// graphics driver reset; `reconnect` the attaches after it (Qt made the
// view's surface again); `throw` makes those later attaches throw
// Standard_NullObject where OpenGl_Context::Init threw it in the reported
// crash. Read at every attach, so that a test can clear it while the app
// runs (the test driver's unset-env).
// On Windows (mitcad#3418) `lost-context` makes every attach leave the
// thread without a current context, as a wglMakeCurrent that fails inside
// OCCT does; `framebuffer` unbinds Qt's framebuffer before the frame's
// check of it, as where Qt could not make it.
enum class GlTestFailure { None, Init, Reconnect, Throw, LostContext, Framebuffer };

GlTestFailure glTestFailure() {
  const QString value = qEnvironmentVariable("MITCAD_TEST_GL_FAILURE");
  if (value == QLatin1String("lost-context")) return GlTestFailure::LostContext;
  if (value == QLatin1String("framebuffer")) return GlTestFailure::Framebuffer;
  if (value == QLatin1String("init")) return GlTestFailure::Init;
  if (value == QLatin1String("reconnect")) return GlTestFailure::Reconnect;
  if (value == QLatin1String("throw")) return GlTestFailure::Throw;
  return GlTestFailure::None;
}

QString glStringText(const char* text) {
  return text != nullptr ? QString::fromLatin1(text) : QStringLiteral("null");
}

// Why OCCT cannot attach to Qt's context, or nothing when it can: a context
// that is not valid or not current, or a driver that answers no GL version
// or vendor. OCCT's Init builds its message from those strings and throws
// on a null one (mitcad#2125).
QString glContextProblem(QOpenGLContext* context, bool noAnswer) {
  if (context == nullptr || !context->isValid()) {
    return QStringLiteral("Qt's OpenGL context is not valid");
  }
  if (QOpenGLContext::currentContext() != context) {
    return QStringLiteral("Qt's OpenGL context is not current");
  }
  QOpenGLFunctions* functions = context->functions();
  const char* version = noAnswer ? nullptr : reinterpret_cast<const char*>(functions->glGetString(GL_VERSION));
  const char* vendor = noAnswer ? nullptr : reinterpret_cast<const char*>(functions->glGetString(GL_VENDOR));
  if (version != nullptr && vendor != nullptr) {
    return QString();
  }
  const char* renderer = noAnswer ? nullptr : reinterpret_cast<const char*>(functions->glGetString(GL_RENDERER));
  return QStringLiteral("the driver answers no GL version or vendor (GL_VERSION %1, GL_VENDOR %2, GL_RENDERER %3)")
      .arg(glStringText(version), glStringText(vendor), glStringText(renderer));
}

#ifdef _WIN32
// What is current on this thread as WGL sees it, against Qt's context
// (mitcad#3418): empty when Qt's own context is current on a device
// context. Qt counts a context as current from its own makeCurrent(); a
// wglMakeCurrent of someone else's that fails makes the thread's context
// not current without Qt knowing.
QString wglCurrentProblem(QOpenGLContext* qt) {
  auto* wgl = qt != nullptr ? qt->nativeInterface<QNativeInterface::QWGLContext>() : nullptr;
  if (wgl == nullptr) {
    return QStringLiteral("Qt's context is not a WGL context");
  }
  const HGLRC current = wglGetCurrentContext();
  if (current == nullptr) {
    return QStringLiteral("no OpenGL context current on the thread");
  }
  if (current != wgl->nativeContext()) {
    return QStringLiteral("another OpenGL context than Qt's current on the thread");
  }
  if (wglGetCurrentDC() == nullptr) {
    return QStringLiteral("Qt's context current without a device context");
  }
  return QString();
}
#endif

} // namespace

void OcctViewer::initializeGL() {
  if (diagNoViewGl()) {
    // A diagnosis of the window's presentation (mitcad#2874): Qt composes
    // the window without OCCT ever using the view's context.
    static bool told = false;
    if (!told) {
      told = true;
      qInfo().noquote() << QStringLiteral("3D view: not attached (MITCAD_DIAG_NO_VIEW_GL)");
    }
    return;
  }
  // The attach path after a reset the view could not recover from
  // (mitcad#5587): Qt made the view's context again, and nothing of OCCT's
  // touches it until MitCad restarts.
  if (m_glLostForGood) {
    return;
  }
  // A failure to attach never ends MitCad (mitcad#2125): the view stays
  // empty, each frame tries again (paintGL), and the failure is told once.
  const GlTestFailure testFailure = glTestFailure();
  const bool reconnect = m_glAttached;
  // After a graphics driver reset (mitcad#3319) the view attaches again
  // only once OCCT let go of its resources of the lost device, and not to
  // the lost context itself.
  if (reconnect && !m_glReset.reason.isEmpty()) {
    if (!m_glReset.released) {
      loseGlForGood(QStringLiteral("a graphics reset (%1), and OCCT's resources of the lost device could not "
                                   "be let go")
                        .arg(m_glReset.reason));
      return;
    }
    if (!m_glReset.lost.isNull() && m_glReset.lost == context()) {
      return;
    }
  }
  const bool noAnswer = testFailure == (reconnect ? GlTestFailure::Reconnect : GlTestFailure::Init);
  // Called from paintGL() with the view's own EGL context current
  // (mitcad#2292): Qt's is not then, and that one was checked as it was made.
#ifdef MITCAD_OCCT_EGL
  const bool viewEglCurrent = m_viewEgl != nullptr && m_viewEgl->context != nullptr && m_viewEgl->context->isCurrent();
#else
  const bool viewEglCurrent = false;
#endif
  QString problem = viewEglCurrent ? QString() : glContextProblem(context(), noAnswer);
#ifdef MITCAD_OCCT_EGL
  if (problem.isEmpty()) {
    problem = prepareViewEgl();
  }
#endif
  if (problem.isEmpty()) {
    const ViewGlCurrent current(*this);
    // An exception that leaves a Qt event handler ends the application.
    try {
      if (!current.ok()) {
        problem = QStringLiteral("the view's own EGL context could not be made current (eglMakeCurrent)");
      } else {
        if (reconnect && testFailure == GlTestFailure::Throw) {
          throw Standard_NullObject("TCollection_ExtendedString : null parameter (MITCAD_TEST_GL_FAILURE)");
        }
        problem = attachGl();
#ifdef _WIN32
        if (testFailure == GlTestFailure::LostContext) {
          wglMakeCurrent(nullptr, nullptr);
        }
#endif
      }
    } catch (const Standard_Failure& failure) {
      problem = QStringLiteral("OCCT failed: %1: %2")
                    .arg(QString::fromLatin1(failure.ExceptionType()), QString::fromUtf8(failure.what()));
    } catch (const std::exception& failure) {
      problem = QStringLiteral("failed: %1").arg(QString::fromUtf8(failure.what()));
    }
#ifdef _WIN32
    // Whether OCCT attached or not, Qt's context current again before Qt
    // goes on: from Qt's first resize, the view's framebuffer is made right
    // after this returns (mitcad#3418).
    const QString restored = restoreQtGlContext();
    if (problem.isEmpty()) {
      problem = restored;
    }
#endif
  }
  if (!problem.isEmpty()) {
    m_glAttachFailed = true;
    reportGlFailure(problem);
    return;
  }
  m_glAttachedTopLevel = window();
  m_glTestScreenChanged = false;
  watchGlTestScreen();
  // The reset status is looked up again in this context (mitcad#3319).
  m_glResetStatusContext = nullptr;
  m_glResetStatus = nullptr;
  watchGlContext();
  if (m_glAttachFailed) {
    m_glAttachFailed = false;
    qInfo().noquote() << QStringLiteral("3D view: attached to the graphics card again");
    // The frame that attached drew nothing.
    QTimer::singleShot(0, this, [this] { requestFrame(); });
  }
  if (!m_glReset.reason.isEmpty()) {
    finishGlReset();
  }
}

// ---------------------------------------------------------------------------
// A graphics driver reset (mitcad#3319)

namespace {

// ARB_robustness / KHR_robustness / OpenGL 4.5 (not in every gl.h).
constexpr GLenum kGuiltyContextReset = 0x8253;
constexpr GLenum kInnocentContextReset = 0x8254;
constexpr GLenum kUnknownContextReset = 0x8255;

using GlResetStatusFunction = GLenum(QOPENGLF_APIENTRYP)();

// How long the view waits for a working context after a reset before it
// tells the user to save and restart.
constexpr int kGlResetWaitMs = 3000;

QString glResetStatusName(GLenum status) {
  switch (status) {
  case kGuiltyContextReset:
    return QStringLiteral("GL_GUILTY_CONTEXT_RESET");
  case kInnocentContextReset:
    return QStringLiteral("GL_INNOCENT_CONTEXT_RESET");
  case kUnknownContextReset:
    return QStringLiteral("GL_UNKNOWN_CONTEXT_RESET");
  default:
    break;
  }
  return QStringLiteral("reset status 0x%1").arg(status, 4, 16, QLatin1Char('0'));
}

} // namespace

unsigned int OcctViewer::glResetStatus(QOpenGLContext& glContext) {
  if (&glContext != m_glResetStatusContext) {
    m_glResetStatusContext = &glContext;
    m_glResetStatus = nullptr;
    // Only where the format asked for reset notification (Windows): a
    // context without it never reports a reset.
    if (viewportSurfaceFormat().testOption(QSurfaceFormat::ResetNotification) ||
        glContext.format().testOption(QSurfaceFormat::ResetNotification)) {
      const QPair<int, int> version = glContext.format().version();
      if (version >= qMakePair(4, 5)) {
        m_glResetStatus = glContext.getProcAddress("glGetGraphicsResetStatus");
      }
      if (m_glResetStatus == nullptr && glContext.hasExtension(QByteArrayLiteral("GL_ARB_robustness"))) {
        m_glResetStatus = glContext.getProcAddress("glGetGraphicsResetStatusARB");
      }
      if (m_glResetStatus == nullptr && glContext.hasExtension(QByteArrayLiteral("GL_KHR_robustness"))) {
        m_glResetStatus = glContext.getProcAddress("glGetGraphicsResetStatusKHR");
      }
    }
  }
  if (m_glResetStatus == nullptr) {
    return GL_NO_ERROR;
  }
  return reinterpret_cast<GlResetStatusFunction>(m_glResetStatus)();
}

QString OcctViewer::glResetFound(bool& lost) {
  lost = false;
  // Tests only: each new value of MITCAD_TEST_GL_RESET is one reset, the
  // view's context left working (the TestDriver's set-env).
  if (!qEnvironmentVariableIsEmpty("MITCAD_TEST_GL_RESET")) {
    const QString value = qEnvironmentVariable("MITCAD_TEST_GL_RESET");
    if (value != m_glTestResetHandled) {
      m_glTestResetHandled = value;
      return QStringLiteral("simulated by MITCAD_TEST_GL_RESET=%1").arg(value);
    }
  } else if (!m_glTestResetHandled.isEmpty()) {
    m_glTestResetHandled.clear();
  }
#ifdef MITCAD_OCCT_EGL
  // The view's own EGL context (mitcad#2292): no reset notification is
  // asked for on Linux.
  if (m_viewEgl != nullptr && m_viewEgl->context != nullptr) {
    return QString();
  }
#endif
  QOpenGLContext* glContext = context();
  if (glContext == nullptr) {
    return QString();
  }
  if (!glContext->isValid()) {
    lost = true;
    return QStringLiteral("Qt found the OpenGL context lost");
  }
  if (QOpenGLContext::currentContext() != glContext) {
    return QString();
  }
  const GLenum status = glResetStatus(*glContext);
  if (status == GL_NO_ERROR) {
    return QString();
  }
  lost = true;
  return glResetStatusName(status);
}

void OcctViewer::noteGlReset(const QString& reason, QOpenGLContext* lost) {
  m_glReset.reason = reason;
  m_glReset.lost = lost;
  m_glReset.released = false;
  m_glReset.otherViewGone = false; // checkAfterOtherViewGone sets it after this
  qInfo().noquote() << QStringLiteral("3D view: graphics reset detected (%1); rebuilding the view").arg(reason);
  // A view that gets no working context in time says so once, as a failed
  // attach does; it goes on trying.
  const quint64 generation = ++m_glResetGeneration;
  QTimer::singleShot(kGlResetWaitMs, this, [this, generation] {
    if (generation != m_glResetGeneration || m_glReset.reason.isEmpty()) {
      return;
    }
    reportGlFailure(QStringLiteral("a graphics reset (%1), and no working OpenGL context %2 s later")
                        .arg(m_glReset.reason)
                        .arg(kGlResetWaitMs / 1000));
  });
  requestFrame();
}

bool OcctViewer::releaseLostGl() {
  const occ::handle<OpenGl_GraphicDriver> driver = occ::handle<OpenGl_GraphicDriver>::DownCast(m_viewer->Driver());
  const occ::handle<OpenGl_View> glView = occ::handle<OpenGl_View>::DownCast(m_view->View());
  if (driver.IsNull() || glView.IsNull() || glView->GlWindow().IsNull()) {
    qDebug().noquote() << QStringLiteral("3D view: letting go of OCCT's resources of the lost device: no OCCT window");
    return false;
  }
  const occ::handle<OpenGl_Context> gl = glView->GlWindow()->GetGlContext();
  // Tests only (mitcad#5587): a value of MITCAD_TEST_GL_RESET that starts
  // with "lost" takes OCCT's context as one that cannot be made current, as
  // in the reported session; the context itself is left working.
  const bool testLost = qEnvironmentVariable("MITCAD_TEST_GL_RESET").startsWith(QLatin1String("lost"));
  // The context the resources were made in: their names are deleted there
  // (nothing happens in a lost one), never in another context, where the
  // same names may stand for its own objects. Each attempt is logged: one
  // per reset, never one per frame.
  bool current = false;
  if (!gl.IsNull() && !testLost) {
    // A wait inside the driver here names the call in the hang's line.
    HangWatchdog::noteGraphicsStep(QStringLiteral("3D view: OCCT's context made current after a graphics reset"));
    current = gl->MakeCurrent();
    HangWatchdog::noteGraphicsStep(QString());
  }
  if (!current) {
    qDebug().noquote() << QStringLiteral(
        "3D view: letting go of OCCT's resources of the lost device: OCCT's context could not be made current");
    return false;
  }
  // An exception that leaves a Qt event handler ends the application.
  try {
    HangWatchdog::noteGraphicsStep(QStringLiteral("3D view: OCCT's resources of the lost device let go"));
    driver->ReleaseContext();
    HangWatchdog::noteGraphicsStep(QString());
  } catch (const Standard_Failure& failure) {
    HangWatchdog::noteGraphicsStep(QString());
    qWarning().noquote() << QStringLiteral("3D view: OCCT failed to let go of its graphics resources: %1: %2")
                                .arg(QString::fromLatin1(failure.ExceptionType()), QString::fromUtf8(failure.what()));
    return false;
  }
  qDebug().noquote() << QStringLiteral("3D view: letting go of OCCT's resources of the lost device: done");
  // Drawn in full at the next frame, which computes the structures again.
  m_view->Invalidate();
  m_glReset.released = true;
  return true;
}

bool OcctViewer::viewContextWorks() const {
  if (!m_glReset.lost.isNull()) {
    return false;
  }
#ifdef MITCAD_OCCT_EGL
  if (m_viewEgl != nullptr && m_viewEgl->context != nullptr) {
    return m_viewEgl->context->isCurrent();
  }
#endif
  QOpenGLContext* glContext = context();
  return glContext != nullptr && glContext->isValid() && QOpenGLContext::currentContext() == glContext;
}

bool OcctViewer::viewContextLost() const {
  QOpenGLContext* glContext = context();
  if (glContext == nullptr) {
    return false;
  }
  return (!m_glReset.lost.isNull() && m_glReset.lost == glContext) || !glContext->isValid();
}

void OcctViewer::rebuildAfterGlReset() {
  if (!m_glReset.released && !releaseLostGl()) {
    // Not tried again at the next frame (mitcad#5587): the lost context is
    // left alone until MitCad restarts.
    loseGlForGood(QStringLiteral("a graphics reset (%1), and OCCT's context could not be made current to let go "
                                 "of its resources")
                      .arg(m_glReset.reason));
    return;
  }
  // Nothing is drawn until Qt gives the view a context that works.
  if (!viewContextWorks()) {
    return;
  }
  // The reconnect path, as after Qt made the view's surface again: OCCT
  // wraps the context anew and keeps the camera.
  initializeGL();
}

void OcctViewer::finishGlReset() {
  qInfo().noquote() << QStringLiteral("Graphics reset detected: %1; view rebuilt").arg(m_glReset.reason);
  const bool otherViewGone = m_glReset.otherViewGone;
  m_glReset = GlReset();
  ++m_glResetGeneration;
  emit glRecovered(otherViewGone ? tr("Closing another design left this 3D view unable to draw; MitCad drew it again.")
                                 : tr("The graphics driver restarted; MitCad redrew its window."));
  // Qt composes the whole window through OpenGL: every widget drawn again.
  if (QWidget* top = window()) {
    top->update();
  }
  m_view->Invalidate();
  // The frame that attached drew nothing.
  QTimer::singleShot(0, this, [this] { requestFrame(); });
}

void OcctViewer::watchGlContext() {
  QOpenGLContext* glContext = context();
  if (glContext == nullptr || glContext == m_glWatchedContext) {
    return;
  }
  QObject::disconnect(m_glContextWatch);
  m_glWatchedContext = glContext;
  // Direct: the context is still there, and may be made current, while
  // its slots run (QOpenGLContext::aboutToBeDestroyed).
  m_glContextWatch = connect(
      glContext, &QOpenGLContext::aboutToBeDestroyed, this, [this, glContext] { glContextAboutToGo(glContext); },
      Qt::DirectConnection);
}

void OcctViewer::glContextAboutToGo(QOpenGLContext* glContext) {
  // After a reset the view could not recover from (mitcad#5587): the lost
  // context is not made current again as Qt destroys it.
  if (m_glLostForGood || !m_glAttached || m_view.IsNull() || m_view->Window().IsNull()) {
    return;
  }
  // Qt destroys a working context of this view (a move to another
  // window): the other views are checked at their next frame as after a
  // close (mitcad#5171).
  if (glContext->isValid()) {
    tellOtherViewsGone();
  }
#ifdef MITCAD_OCCT_EGL
  // OCCT draws in the view's own EGL context (mitcad#2292), which Qt's
  // does not take with it.
  if (m_viewEgl != nullptr && m_viewEgl->context != nullptr) {
    return;
  }
#endif
  if (m_glReset.reason.isEmpty()) {
    // A working context Qt replaces (a move to another window) leaves
    // OCCT's resources in the contexts that share them, as before.
    if (glContext->isValid()) {
      return;
    }
    noteGlReset(QStringLiteral("Qt found the OpenGL context lost"), nullptr);
    emit graphicsReset();
  }
  if (m_glReset.lost == glContext) {
    m_glReset.lost = nullptr;
  }
  if (!m_glReset.released) {
    // In the context Qt is about to destroy, which is still there.
    makeCurrent();
    if (!releaseLostGl()) {
      loseGlForGood(QStringLiteral("a graphics reset (%1), and OCCT's context could not be made current to let "
                                   "go of its resources")
                        .arg(m_glReset.reason));
    }
  }
}

void OcctViewer::loseGlForGood(const QString& reason) {
  if (m_glLostForGood) {
    return;
  }
  m_glLostForGood = true;
  // The 3 s wait for a working context (noteGlReset) is over.
  ++m_glResetGeneration;
  // Where the window no longer answers after this (Qt's composition of it
  // waiting in the driver), a system message box says so
  // (HangWatchdog::noteGraphicsLost).
  HangWatchdog::noteGraphicsLost();
  reportGlFailure(reason);
  qInfo().noquote() << QStringLiteral("3D view: lost until MitCad restarts; its OpenGL context is left alone");
  // Not from within the frame that found it: once it has returned.
  QTimer::singleShot(0, this, [this] { hideAfterGlLoss(); });
}

void OcctViewer::hideAfterGlLoss() {
  if (isHidden()) {
    return;
  }
  // Its place kept: the layouts and the panels over it stay where they are.
  QSizePolicy policy = sizePolicy();
  policy.setRetainSizeWhenHidden(true);
  setSizePolicy(policy);
  hide();
  if (QWidget* top = window()) {
    top->update();
  }
  qInfo().noquote() << QStringLiteral("3D view: hidden after a graphics reset; the window is drawn without it");
}

// ---------------------------------------------------------------------------
// Another view let go of its context (mitcad#5171)

#ifndef GL_VERTEX_ARRAY_BINDING
#define GL_VERTEX_ARRAY_BINDING 0x85B5
#endif

void OcctViewer::tellOtherViewsGone() {
  // Not while the application ends: every view goes then.
  if (QCoreApplication::closingDown()) {
    return;
  }
  // A copy: a view told may not go meanwhile, but the list is not this
  // function's to hold while others run.
  const std::vector<OcctViewer*> others = liveViews();
  for (OcctViewer* other : others) {
    if (other != this) {
      other->noteOtherViewGone(m_viewNumber);
    }
  }
}

void OcctViewer::noteOtherViewGone(int gone) {
  // A view lost until MitCad restarts (mitcad#5587) checks nothing.
  if (m_glLostForGood || !m_glAttached || m_view.IsNull() || m_view->Window().IsNull()) {
    return; // never drawn: its first frame attaches anew
  }
  m_otherViewGone = gone;
  // Drawn in full at its next frame, not from OCCT's kept frame, and its
  // window composed anew (every widget of it drawn again, as after a
  // graphics reset). A hidden view (another design's tab) is drawn and
  // checked once it is shown.
  m_view->Invalidate();
  if (m_documentVisible) {
    requestFrame();
    if (QWidget* top = window()) {
      top->update();
    }
  }
}

void OcctViewer::checkAfterOtherViewGone() {
  const int gone = std::exchange(m_otherViewGone, 0);
  if (m_view.IsNull() || m_view->Window().IsNull()) {
    return;
  }
  const occ::handle<OpenGl_Context> gl = glContextOf(m_view);
  if (gl.IsNull() || !gl->IsValid() || gl->core11fwd == nullptr) {
    return;
  }
  ViewGlState state;
  // The context OCCT drew in: Qt's own EGL one of this view, or the view's
  // own where Qt runs on GLX (mitcad#2292), which Qt does not count.
#ifdef MITCAD_OCCT_EGL
  state.contextCurrent =
      static_cast<const void*>(eglGetCurrentContext()) == static_cast<const void*>(gl->RenderingContext());
  if (m_viewEgl == nullptr || m_viewEgl->context == nullptr) {
    state.contextCurrent = state.contextCurrent && QOpenGLContext::currentContext() == context();
  }
#else
  state.contextCurrent = QOpenGLContext::currentContext() == context();
#endif
  // Read only in the view's own context: in another one the names mean
  // that context's objects.
  if (state.contextCurrent) {
    GLint framebuffer = 0;
    gl->core11fwd->glGetIntegerv(GL_FRAMEBUFFER_BINDING, &framebuffer);
    state.framebuffer = static_cast<unsigned int>(framebuffer);
    if (gl->arbFBO != nullptr) {
      state.framebufferStatus = gl->arbFBO->glCheckFramebufferStatus(GL_FRAMEBUFFER);
    }
    // OCCT makes and binds a vertex array of its own in a core profile
    // (OpenGl_Context::BindDefaultVao at every frame).
    state.coreProfile = gl->core11ffp == nullptr && gl->core32 != nullptr;
    if (state.coreProfile) {
      GLint vertexArray = 0;
      gl->core11fwd->glGetIntegerv(GL_VERTEX_ARRAY_BINDING, &vertexArray);
      state.vertexArray = static_cast<unsigned int>(vertexArray);
      state.vertexArrayValid =
          vertexArray != 0 && gl->core32->glIsVertexArray(static_cast<GLuint>(vertexArray)) == GL_TRUE;
    }
    // A lost context answers GL_CONTEXT_LOST at every call: a few at most.
    for (int i = 0; i < 8; ++i) {
      const GLenum error = gl->core11fwd->glGetError();
      if (error == GL_NO_ERROR) {
        break;
      }
      state.errors.push_back(error);
    }
  }
  qInfo().noquote() << viewGlStateLine(m_viewNumber, gone, state);
  QString broken = viewGlBroken(state);
  // Tests only: the state counted as broken, the context left working.
  if (broken.isEmpty() && !qEnvironmentVariableIsEmpty("MITCAD_TEST_GL_OTHER_VIEW_GONE")) {
    broken = QStringLiteral("simulated by MITCAD_TEST_GL_OTHER_VIEW_GONE");
  }
  if (broken.isEmpty() || !m_glReset.reason.isEmpty()) {
    return;
  }
  // OCCT's resources let go and the view attached again at its next frame,
  // through the graphics reset's path (rebuildAfterGlReset).
  noteGlReset(QStringLiteral("3D view %1 let go of its OpenGL context, and this view's state was left broken: %2")
                  .arg(gone)
                  .arg(broken),
              nullptr);
  m_glReset.otherViewGone = true;
}

void OcctViewer::watchGlTestScreen() {
  // Only under MITCAD_TEST_GL_FAILURE (mitcad#2125): a screen change of the
  // window the view attached in (the TestDriver's screen-change) counts as
  // Qt making the view's surface again, as it may when the system
  // announces its screens again after a graphics driver reset.
  QWindow* handle = window()->windowHandle();
  if (qEnvironmentVariableIsEmpty("MITCAD_TEST_GL_FAILURE") || handle == nullptr ||
      handle == m_glTestScreenWindow) {
    return;
  }
  if (m_glTestScreenConnection) {
    disconnect(m_glTestScreenConnection);
  }
  m_glTestScreenWindow = handle;
  m_glTestScreenConnection = connect(handle, &QWindow::screenChanged, this, [this] {
    if (qEnvironmentVariableIsEmpty("MITCAD_TEST_GL_FAILURE")) return;
    m_glTestScreenChanged = true;
    requestFrame();
  });
}

void OcctViewer::reportGlFailure(const QString& reason) {
  // Once until a frame is drawn again: a failed attach is tried at every
  // frame.
  if (m_glFailureTold) return;
  m_glFailureTold = true;
  qWarning().noquote() << QStringLiteral("3D view: no graphics: %1").arg(reason);
  // A start that could not draw with OpenGL and started again where the
  // window draws (mitcad#2292, framework/GraphicsStart.hpp): the view never
  // had graphics, and a restart would not give it any.
  if (!m_glAttached && !graphicsStartFailure().isEmpty()) {
    emit glFailed(tr("The 3D view cannot start with this graphics driver. The rest of MitCad works; the user "
                     "guide's Linux section says what to try."));
    return;
  }
  // Every design's recovery copy first (mitcad#5863), also where no reset
  // was found before the graphics failed; written already, nothing more.
  emit graphicsReset();
  emit glFailed(tr("The 3D view lost its connection to the graphics card. Save your work and restart MitCad."));
}

#ifdef _WIN32
QString OcctViewer::restoreQtGlContext() {
  QOpenGLContext* qt = context();
  if (qt == nullptr || !qt->isValid()) {
    return QStringLiteral("Qt's OpenGL context is not valid after the attach");
  }
  const QString left = wglCurrentProblem(qt);
  if (left.isEmpty()) {
    return QString();
  }
  // Qt's context on Qt's offscreen surface, with the view's framebuffer
  // bound where Qt has made it already (an attach from a frame).
  makeCurrent();
  const QString after = wglCurrentProblem(qt);
  qWarning().noquote() << QStringLiteral("3D view: the attach left %1; Qt's context made current again: %2")
                              .arg(left, after.isEmpty() ? QStringLiteral("yes") : after);
  if (after.isEmpty()) {
    return QString();
  }
  return QStringLiteral("Qt's OpenGL context could not be made current again after the attach (%1)").arg(after);
}

QString OcctViewer::qtFramebufferProblem() {
  QOpenGLFunctions* gl = context()->functions();
  if (glTestFailure() == GlTestFailure::Framebuffer) {
    // The driver's own function: Qt's QOpenGLFunctions turns a binding of
    // framebuffer 0 into one of the view's framebuffer during paintGL().
    using BindFramebuffer = void(APIENTRY*)(GLenum, GLuint);
    const auto bind = reinterpret_cast<BindFramebuffer>(context()->getProcAddress("glBindFramebuffer"));
    if (bind != nullptr) {
      bind(GL_FRAMEBUFFER, 0);
    }
  }
  const GLuint own = defaultFramebufferObject();
  if (own == 0) {
    return QStringLiteral("Qt made no framebuffer for the view");
  }
  GLint bound = 0;
  gl->glGetIntegerv(GL_FRAMEBUFFER_BINDING, &bound);
  if (static_cast<GLuint>(bound) != own) {
    return QStringLiteral("Qt's framebuffer for the view is not bound (framebuffer %1 is, not %2): the frame would "
                          "not reach the window")
        .arg(bound)
        .arg(own);
  }
  const GLenum status = gl->glCheckFramebufferStatus(GL_FRAMEBUFFER);
  if (status != GL_FRAMEBUFFER_COMPLETE) {
    return QStringLiteral("Qt's framebuffer for the view is not complete (status 0x%1): the frame would not reach "
                          "the window")
        .arg(status, 4, 16, QLatin1Char('0'));
  }
  return QString();
}
#endif

void OcctViewer::applyViewportSamples(const QString& vendor, const QString& renderer, bool driverKnown) {
#ifdef _WIN32
  constexpr bool windows = true;
#else
  constexpr bool windows = false;
#endif
  if (driverKnown) {
    // Kept for a later change of Preferences' Anti-aliasing (mitcad#5002).
    m_glVendor = vendor;
    m_glRenderer = renderer;
    m_glDriverKnown = true;
  }
  const QString aa = qEnvironmentVariable("MITCAD_VIEWPORT_AA");
  const ViewportSamples chosen =
      viewportSamples(aa, vendor, renderer, windows && driverKnown, m_antialiasing, driverKnown ? m_maxSamples : 0);
  Graphic3d_RenderingParams& params = m_view->ChangeRenderingParams();
  // During a live window resize the resize's samples (mitcad#2967); its
  // end puts the configured ones back.
  params.NbMsaaSamples =
      m_liveResize.live() ? liveResizeSamples(chosen.samples, liveResizeWithoutSamples()) : chosen.samples;
  // OCCT 8's flag affects its ray tracer, not this raster viewport.
  params.IsAntialiasingEnabled = chosen.rayAntialiasing;
  // The samples outside a live window resize (mitcad#2967, endLiveResize).
  m_configuredSamples = chosen.samples;
  if (!driverKnown) {
    return; // told with the driver, at the first attach
  }
  // Every view has the same driver: a line once a session, and again when
  // Preferences' Anti-aliasing changes it (once for all windows).
  static bool warned = false;
  if (!chosen.knownValue && !warned) {
    warned = true;
    qWarning().noquote() << QStringLiteral("Unknown MITCAD_VIEWPORT_AA; keeping the default: %1").arg(aa);
  }
  static QString told;
  if (chosen.line == told) {
    return;
  }
  told = chosen.line;
  qInfo().noquote() << chosen.line;
}

void OcctViewer::setViewportAntialiasing(ViewportAntialiasing choice) {
  if (choice == m_antialiasing) {
    return;
  }
  m_antialiasing = choice;
  const int before = m_configuredSamples;
  // Before the first attach the choice waits for the driver (attachGl).
  applyViewportSamples(m_glVendor, m_glRenderer, m_glDriverKnown);
  if (m_glDriverKnown && m_configuredSamples != before) {
    // Drawn again with the new samples, as after a live resize
    // (endLiveResize): OCCT makes its framebuffers anew at the next frame.
    m_view->Invalidate();
    requestFrame();
  }
}

QString OcctViewer::attachGl() {
  const qreal ratio = devicePixelRatioF();
  const int viewWidth = qRound(width() * ratio);
  const int viewHeight = qRound(height() * ratio);
#ifdef _WIN32
  // OCCT draws on the window of Qt's offscreen surface (occtDrawable).
  // Without one, OCCT would take the screen's device context (GetDC of no
  // window), where Qt's context cannot be made current: OCCT's failing
  // wglMakeCurrent would leave the thread without any context (mitcad#3418).
  if (occtDrawable() == Aspect_Drawable()) {
    return QStringLiteral("Qt's OpenGL surface for the view has no window (no window's device context is current)");
  }
#endif

#ifdef MITCAD_OCCT_EGL
  // OCCT draws through EGL (mitcad#2031): its driver names Qt's context.
  // Qt on X11 with its GLX integration (QT_XCB_GL_INTEGRATION set by the
  // user, or the start-up's restart when EGL could not draw the window,
  // mitcad#2292) has none: the driver names the view's own EGL context
  // then, current here (initializeGL), made by prepareViewEgl(). Checked
  // before OCCT's Init, which finds no current EGL context otherwise and
  // could only say it did not attach.
  auto* egl = context()->nativeInterface<QNativeInterface::QEGLContext>();
  const occ::handle<QtEglGraphicDriver> eglDriver = occ::handle<QtEglGraphicDriver>::DownCast(m_viewer->Driver());
  const bool ownContext = m_viewEgl != nullptr && m_viewEgl->context != nullptr && m_viewEgl->context->isCurrent();
  if ((egl == nullptr && !ownContext) || eglDriver.IsNull()) {
    return QStringLiteral("Qt's OpenGL context is not an EGL context (platform %1, QT_XCB_GL_INTEGRATION %2); "
                          "OCCT draws through EGL")
        .arg(QGuiApplication::platformName(), qEnvironmentVariable("QT_XCB_GL_INTEGRATION"));
  }
  // The view's own context was made with the widget's format.
  const QSurfaceFormat::OpenGLContextProfile profile =
      ownContext ? format().profile() : context()->format().profile();
#else
  const QSurfaceFormat::OpenGLContextProfile profile = context()->format().profile();
#endif
  const occ::handle<OpenGl_Context> glContext = new OpenGl_Context();
  if (!glContext->Init(profile == QSurfaceFormat::CoreProfile)) {
    return QStringLiteral("OCCT could not attach to the OpenGL context");
  }
  // A core profile draws lines wider than a pixel as quads (OCCT patch
  // 1840): the sketch dashes are laid short by half a line's width
  // (mitcad#3076).
  m_wideLineQuads = profile == QSurfaceFormat::CoreProfile;
#ifdef MITCAD_OCCT_EGL
  if (ownContext) {
    eglDriver->useEglContext(m_viewEgl->context->display(), m_viewEgl->context->context());
  } else {
    eglDriver->useEglContext(egl->display(), egl->nativeContext());
  }
#endif

  occ::handle<Aspect_NeutralWindow> window =
      occ::handle<Aspect_NeutralWindow>::DownCast(m_view->Window());
  // The view's first attach, also when an earlier one failed half-way.
  const bool firstTime = !m_glAttached;
  const bool hadWindow = !window.IsNull();
  if (!hadWindow) {
    window = new Aspect_NeutralWindow();
    window->SetVirtual(true);
  }
  // A surface made again (a re-parenting, a full screen switch) may come at
  // another size: the view keeps the height it shows, as a resize does
  // (mitcad#1000); OCCT would keep the shorter side.
  // The first window keeps a framing made before it (settleCamera).
  const double shownHeight = (firstTime && !m_fitMade) ? 0.0 : visibleHeight();
  window->SetNativeHandle(occtDrawable());
#ifdef MITCAD_OCCT_EGL
  // A surfaceless EGL view gets a framebuffer of OCCT's own at this size
  // until paintGL() wraps Qt's: never an empty one.
  window->SetSize(std::max(1, viewWidth), std::max(1, viewHeight));
#else
  window->SetSize(viewWidth, viewHeight);
#endif
  // SetWindow wraps the same Qt native context in a new OCCT context and
  // shares the previous wrapper's shader manager. Keep that old wrapper
  // alive until its shared manager has an explicit new owner: its destructor
  // clears the manager's context pointer while it still owns that pointer.
  occ::handle<OpenGl_Context> previous = hadWindow ? glContextOf(m_view) : occ::handle<OpenGl_Context>();
  logGlBinding("before SetWindow", this, previous);
  // A throw here is caught and told by initializeGL() (mitcad#2125).
  m_view->SetWindow(window, glContext->RenderingContext());
#ifdef MITCAD_OCCT_EGL
  // OCCT bound a framebuffer of its own for a surfaceless view: Qt's again.
  // In the view's own context paintGL() binds the view's framebuffer.
  if (!ownContext) {
    context()->functions()->glBindFramebuffer(GL_FRAMEBUFFER, defaultFramebufferObject());
  }
#endif
  const occ::handle<OpenGl_Context> attached = glContextOf(m_view);
  logGlBinding("after SetWindow", this, attached);
  attached->ShaderManager()->SetContext(attached.get());
  previous.Nullify();
  logGlBinding("after context handover", this, attached);
  if (shownHeight > 0.0 && std::isfinite(shownHeight)) {
    setVisibleHeight(*m_view->Camera(), shownHeight);
  }

#ifdef __APPLE__
  QObject::disconnect(m_renderedContextCleanup);
  m_renderedContextCleanup = connect(context(), &QOpenGLContext::aboutToBeDestroyed, this,
      &OcctViewer::releaseRenderedSurfaceContext, Qt::DirectConnection);
#endif

  if (firstTime) {
    if (!m_fitMade) {
      // Until a fit or a new design's framing (mitcad#1000) is made: one
      // made before the view had its window (settleCamera) stays.
      m_view->SetSize(250.0); // an empty scene shows about 250 mm
    }
    if (m_cubeShown) { // not while Show the orientation cube is off (mitcad#5428)
      m_context->Display(m_orientationCube, 0, 0, false);
    }
    updateGrid(true);
    // Through OCCT's functions in the view's own context (mitcad#2292),
    // where Qt's is not current.
#ifdef MITCAD_OCCT_EGL
    const auto glString = [&](GLenum name) {
      return reinterpret_cast<const char*>(ownContext ? attached->core11fwd->glGetString(name)
                                                      : context()->functions()->glGetString(name));
    };
#else
    const auto glString = [this](GLenum name) {
      return reinterpret_cast<const char*>(context()->functions()->glGetString(name));
    };
#endif
    const char* renderer = glString(GL_RENDERER);
    // The most samples the driver allows: Preferences' Anti-aliasing is
    // kept within it (mitcad#5002) and offers 8x only up to it.
    GLint maxSamples = 0;
#ifdef MITCAD_OCCT_EGL
    if (ownContext) {
      attached->core11fwd->glGetIntegerv(GL_MAX_SAMPLES, &maxSamples);
    } else {
      context()->functions()->glGetIntegerv(GL_MAX_SAMPLES, &maxSamples);
    }
#else
    context()->functions()->glGetIntegerv(GL_MAX_SAMPLES, &maxSamples);
#endif
    m_maxSamples = std::max(0, int(maxSamples));
    // The view's samples for this driver (mitcad#2874: none on Windows with
    // Intel's), before its first frame: OCCT makes its framebuffers only as
    // it draws, so none was made with the samples of before.
    const char* vendor = glString(GL_VENDOR);
    applyViewportSamples(QString::fromLatin1(vendor != nullptr ? vendor : ""),
                         QString::fromLatin1(renderer != nullptr ? renderer : ""), true);
    // The driver's version, for error reports (mitcad#61).
    const char* version = glString(GL_VERSION);
    m_glVersion = QString::fromLatin1(version != nullptr ? version : "");
    if (timingLogged()) {
      const QScreen* display = screen();
      qDebug().noquote() << QStringLiteral("Viewport timing environment: renderer=%1; GL=%2; "
                                          "scale=%3; logical=%4x%5; backing=%6x%7; refresh=%8 Hz; "
                                          "GL_MAX_SAMPLES=%9; configured-msaa=%10; ray-aa=%11")
                                .arg(QString::fromLatin1(renderer != nullptr ? renderer : "unknown"), m_glVersion)
                                .arg(ratio).arg(width()).arg(height()).arg(viewWidth).arg(viewHeight)
                                .arg(display ? display->refreshRate() : 0).arg(maxSamples)
                                .arg(m_view->RenderingParams().NbMsaaSamples)
                                .arg(m_view->RenderingParams().IsAntialiasingEnabled ? 1 : 0);
    }
    emit glInitialized(QString::fromLatin1(renderer != nullptr ? renderer : "unknown"));
  }
  m_glAttached = true;
  m_compositionPending = true;
#ifdef _WIN32
  m_qtFramebufferToCheck = true; // before the next frame (paintView)
#endif
  return QString();
}

namespace {

// "OpenGL 4.5 compatibility, RGBA 8/8/8/8, depth 24, stencil 8".
QString surfaceFormatText(const QSurfaceFormat& format) {
  QString type = QStringLiteral("default");
  if (format.renderableType() == QSurfaceFormat::OpenGL) {
    type = QStringLiteral("OpenGL");
  } else if (format.renderableType() == QSurfaceFormat::OpenGLES) {
    type = QStringLiteral("OpenGL ES");
  }
  QString profile;
  if (format.profile() == QSurfaceFormat::CoreProfile) {
    profile = QStringLiteral(" core");
  } else if (format.profile() == QSurfaceFormat::CompatibilityProfile) {
    profile = QStringLiteral(" compatibility");
  }
  return QStringLiteral("%1 %2.%3%4, RGBA %5/%6/%7/%8, depth %9, stencil %10")
      .arg(type)
      .arg(format.majorVersion())
      .arg(format.minorVersion())
      .arg(profile)
      .arg(format.redBufferSize())
      .arg(format.greenBufferSize())
      .arg(format.blueBufferSize())
      .arg(format.alphaBufferSize())
      .arg(format.depthBufferSize())
      .arg(format.stencilBufferSize());
}

QString surfaceTypeText(QSurface::SurfaceType type) {
  if (type == QSurface::RasterSurface) {
    return QStringLiteral("raster");
  }
  if (type == QSurface::OpenGLSurface) {
    return QStringLiteral("OpenGL");
  }
  if (type == QSurface::VulkanSurface) {
    return QStringLiteral("Vulkan");
  }
  if (type == QSurface::MetalSurface) {
    return QStringLiteral("Metal");
  }
  if (type == QSurface::Direct3DSurface) {
    return QStringLiteral("Direct3D");
  }
  return QStringLiteral("other (%1)").arg(static_cast<int>(type));
}

} // namespace

void OcctViewer::logComposition() {
  // The view is a texture that Qt composes with the window's other widgets
  // (QOpenGLWidget): the top-level window's surface and format decide how
  // the widgets over it show (they need the window's alpha where the view
  // is). On Wayland the owner's desktop showed the view but not the Start
  // page and the bars over it (mitcad#2031); this line says what the window
  // had.
  const QWidget* top = window();
  const QWindow* handle = top != nullptr ? top->windowHandle() : nullptr;
  QString windowText = QStringLiteral("no native window");
  if (handle != nullptr) {
    windowText = QStringLiteral("%1, %2, exposed %3")
                     .arg(surfaceTypeText(handle->surfaceType()), surfaceFormatText(handle->format()),
                          handle->isExposed() ? QStringLiteral("yes") : QStringLiteral("no"));
  }
  QString surfaceText = QStringLiteral("not EGL");
#ifdef MITCAD_OCCT_EGL
  if (m_viewEgl != nullptr && m_viewEgl->context != nullptr) {
    // Qt on GLX (mitcad#2292).
    surfaceText = QStringLiteral("the view's own EGL context (%1), read back into Qt's framebuffer")
                      .arg(m_viewEgl->context->description());
  } else if (auto* egl = context()->nativeInterface<QNativeInterface::QEGLContext>()) {
    const EGLSurface surface = eglGetCurrentSurface(EGL_DRAW);
    if (surface == EGL_NO_SURFACE) {
      surfaceText = QStringLiteral("surfaceless");
    } else {
      EGLint width = 0;
      EGLint height = 0;
      eglQuerySurface(egl->display(), surface, EGL_WIDTH, &width);
      eglQuerySurface(egl->display(), surface, EGL_HEIGHT, &height);
      surfaceText = QStringLiteral("an EGL surface %1x%2").arg(width).arg(height);
    }
  }
#endif
  // The widgets shown over the view: its own children (the Start page, the
  // cube's controls) and the later siblings that cross it (the Floating
  // layout's rows and cards).
  QStringList over;
  // Where they are in the window (mitcad#2975): a report at a fractional
  // display scale needs the view's and the Start page's rectangles.
  QStringList placed;
  const auto rectText = [](const QRect& rect) {
    return QStringLiteral("%1,%2 %3x%4").arg(rect.x()).arg(rect.y()).arg(rect.width()).arg(rect.height());
  };
  const auto widgetName = [](const QWidget* widget) {
    return widget->objectName().isEmpty() ? QString::fromLatin1(widget->metaObject()->className())
                                          : widget->objectName();
  };
  const QRect area(mapTo(top, QPoint(0, 0)), size());
  for (const QWidget* child : findChildren<QWidget*>(Qt::FindDirectChildrenOnly)) {
    if (child->isVisible() && !child->isWindow()) {
      over << widgetName(child);
      placed << QStringLiteral("%1 %2").arg(widgetName(child), rectText(QRect(child->mapTo(top, QPoint(0, 0)),
                                                                             child->size())));
    }
  }
  if (const QWidget* holder = parentWidget()) {
    bool after = false;
    for (const QObject* object : holder->children()) {
      const auto* sibling = qobject_cast<const QWidget*>(object);
      if (sibling == this) {
        after = true;
        continue;
      }
      if (!after || sibling == nullptr || !sibling->isVisible() || sibling->isWindow()) {
        continue;
      }
      const QRect rect(sibling->mapTo(top, QPoint(0, 0)), sibling->size());
      if (rect.intersects(area)) {
        over << widgetName(sibling);
        placed << QStringLiteral("%1 %2").arg(widgetName(sibling), rectText(rect));
      }
    }
  }
  // The scale, the window's and the view's rectangles, the sizes of Qt's
  // framebuffer and of what OCCT draws (device pixels), then the widgets'.
  const qreal ratio = devicePixelRatioF();
  int drawnWidth = 0;
  int drawnHeight = 0;
  if (!m_view->Window().IsNull()) {
    m_view->Window()->Size(drawnWidth, drawnHeight);
  }
  const QSize framebuffer = qtViewFramebuffer(size(), ratio);
  QString geometryText = QStringLiteral("scale %1, window %2x%3, view %4, framebuffer %5x%6, drawn %7x%8")
                             .arg(ratio)
                             .arg(top != nullptr ? top->width() : 0)
                             .arg(top != nullptr ? top->height() : 0)
                             .arg(rectText(area))
                             .arg(framebuffer.width())
                             .arg(framebuffer.height())
                             .arg(drawnWidth)
                             .arg(drawnHeight);
  if (!placed.isEmpty()) {
    geometryText += QStringLiteral(", ") + placed.join(QStringLiteral(", "));
  }
  qInfo().noquote() << QStringLiteral("View composition: platform %1; window surface %2; view context %3, "
                                      "drawing into %4; widgets over the view: %5; %6")
                           .arg(QGuiApplication::platformName(), windowText, surfaceFormatText(context()->format()),
                                surfaceText,
                                over.isEmpty() ? QStringLiteral("none") : over.join(QStringLiteral(", ")),
                                geometryText);
}

void OcctViewer::watchHeadlessParent() {
  if (m_headlessParent == parentWidget()) return;
  if (m_headlessParent) m_headlessParent->removeEventFilter(this);
  m_headlessParent = parentWidget();
  if (m_headlessParent) m_headlessParent->installEventFilter(this);
}

void OcctViewer::logHeadlessViewArea() {
  // A headless test's view never initializes OpenGL, so resizeGL does not
  // log its place. Its layout still places it (it keeps its size while
  // hidden): the same line, for scripts that wait for the window's layout.
  // Pointer steps in the view still fail, without a viewer to send to.
  const QPoint corner = mapTo(window(), QPoint(0, 0));
  const QRect area(corner, size());
  if (area.isEmpty() || area == m_headlessArea) return;
  m_headlessArea = area;
  qDebug().noquote() << QStringLiteral("View area %1 %2 %3 %4")
                            .arg(area.x())
                            .arg(area.y())
                            .arg(area.width())
                            .arg(area.height());
}

void OcctViewer::resizeGL(int width, int height) {
  QOpenGLWidget::resizeGL(width, height);
  applyDevicePixelRatio(); // a move to another screen resizes the view
  logViewArea();
  if (!m_cubePlace.isDefault() || m_cubeMove) {
    // A moved cube clamped or moved off a card in the new size: OCCT's
    // cube where its buttons go (mitcad#3347).
    applyCubePersistence();
  }
  placeHomeButton();
  placeCubeArrows();
  m_loggedCamera.clear(); // the cube's places moved
  m_sizesToCheck = true;  // logged after the next frame (logViewSizes)
#ifdef _WIN32
  // Qt made the view's framebuffer again at the new size (mitcad#3418).
  m_qtFramebufferToCheck = true;
#endif
  m_restTimer->start();
  // A window resized by dragging is resized in steps: one navigation.
  navigationStep();
}

namespace {
std::optional<QSurfaceFormat>& checkedViewportFormat() {
  static std::optional<QSurfaceFormat> format;
  return format;
}
} // namespace

void useViewportSurfaceFormat(const QSurfaceFormat& format) {
  checkedViewportFormat() = format;
}

QSurfaceFormat viewportFallbackSurfaceFormat() {
  QSurfaceFormat format;
  format.setDepthBufferSize(24);
  format.setStencilBufferSize(8);
  // Version 2.0 without a profile: the driver's highest compatibility
  // version (Mesa and NVIDIA give it for a legacy request).
  format.setVersion(2, 0);
  format.setProfile(QSurfaceFormat::NoProfile);
  format.setOption(QSurfaceFormat::DeprecatedFunctions);
  format.setRenderableType(QSurfaceFormat::OpenGL);
  return format;
}

QSurfaceFormat viewportSurfaceFormat() {
  if (checkedViewportFormat()) {
    return *checkedViewportFormat();
  }
  QSurfaceFormat format;
  format.setDepthBufferSize(24);
  format.setStencilBufferSize(8);
#ifdef Q_OS_MACOS
  // macOS offers legacy 2.1 or forward-compatible core 3.2-4.1 contexts;
  // OCCT needs shaders. DeprecatedFunctions would remove the required
  // forward-compatible flag, and unlike profiles cannot share resources.
  format.setVersion(4, 1);
  format.setProfile(QSurfaceFormat::CoreProfile);
#else
  // OCCT's GLX backend needs compatibility: core reads Qt's pbuffer with
  // XGetWindowAttributes(). DeprecatedFunctions prevents Mesa promoting a
  // forward-compatible request to core. Keep the existing WGL/GLX format;
  // through EGL on Linux (mitcad#2031) the same compatibility context.
  format.setVersion(4, 5);
  format.setProfile(QSurfaceFormat::CompatibilityProfile);
  format.setOption(QSurfaceFormat::DeprecatedFunctions);
#ifdef _WIN32
  // A graphics driver reset (mitcad#3319: Windows resets a driver that
  // stops answering) is told to the contexts where the driver offers it
  // (WGL_ARB_create_context_robustness; ignored where it does not): Qt
  // then finds its window's context lost instead of composing the window
  // with it, and the view rebuilds its own (OcctViewer::paintView). Every
  // context shares this default format, as contexts that share resources
  // must agree on it. Without it for a diagnosis
  // (MITCAD_DIAG_NO_RESET_NOTIFICATION, mitcad#2874): the contexts are then
  // made as before 0.82.0.
  if (!present::diagSwitch("NO_RESET_NOTIFICATION")) {
    format.setOption(QSurfaceFormat::ResetNotification);
  }
  // MITCAD_DIAG_SWAP_INTERVAL: how many display refreshes a swap waits for.
  if (const int interval = present::diagSwapInterval(); interval >= 0) {
    format.setSwapInterval(interval);
  }
#endif
#ifdef MITCAD_OCCT_EGL
  // Desktop OpenGL by name: Qt resolves the default renderable type to
  // OpenGL ES on NVIDIA's EGL, and an ES 4.5 context does not exist there
  // (EGL_BAD_MATCH for every context, so no 3D view). Mesa resolves the
  // default to OpenGL already; OCCT needs desktop OpenGL on both.
  format.setRenderableType(QSurfaceFormat::OpenGL);
#endif
#endif
  return format;
}

Aspect_Drawable OcctViewer::occtDrawable() {
#ifdef _WIN32
  // On Windows Qt's offscreen surface is a hidden window OCCT can use directly.
  return reinterpret_cast<Aspect_Drawable>(WindowFromDC(wglGetCurrentDC()));
#elif defined(Q_OS_MACOS)
  // OCCT's Apple backend takes an NSView as the window and uses the
  // NSOpenGLContext that is current. OCCT's Qt sample passes the widget's own
  // winId(), but that turns the widget into a native child view, which Qt
  // stacks above its siblings; the top-level window's view is already native,
  // does not change the layout and stays the same while the widget lives.
  return static_cast<Aspect_Drawable>(window()->winId());
#elif defined(MITCAD_OCCT_EGL)
  // OCCT on EGL (mitcad#2031) takes the surface current with Qt's context:
  // Qt's offscreen pbuffer, or none (surfaceless). Another surface than
  // the view's attaches again (paintGL()).
  return static_cast<Aspect_Drawable>(reinterpret_cast<std::uintptr_t>(eglGetCurrentSurface(EGL_DRAW)));
#else
  if (!m_glxWindow) {
    m_glxWindow = std::make_unique<QWindow>();
    m_glxWindow->setTitle(QStringLiteral("MitCad OpenGL helper"));
    m_glxWindow->setSurfaceType(QSurface::OpenGLSurface);
    m_glxWindow->setFormat(context()->format());
    m_glxWindow->create();
  }
  return static_cast<Aspect_Drawable>(m_glxWindow->winId());
#endif
}

#ifdef MITCAD_OCCT_EGL
QString OcctViewer::prepareViewEgl() {
  // Qt's own EGL context: OCCT draws with it, nothing to make.
  if (context() == nullptr || context()->nativeInterface<QNativeInterface::QEGLContext>() != nullptr) {
    return QString();
  }
  if (m_viewEgl == nullptr) {
    m_viewEgl = std::make_unique<ViewEgl>();
  }
  if (m_viewEgl->context != nullptr) {
    return QString();
  }
  if (!m_viewEgl->failure.isEmpty()) {
    return m_viewEgl->failure;
  }
  // Made while Qt's GLX context is not current: libglvnd makes no EGL
  // context current while another API's is (ViewEglContext's check does).
  QOpenGLContext* qt = QOpenGLContext::currentContext();
  QSurface* surface = qt != nullptr ? qt->surface() : nullptr;
  GLint bound = 0;
  if (qt != nullptr) {
    qt->functions()->glGetIntegerv(GL_FRAMEBUFFER_BINDING, &bound);
    qt->doneCurrent();
  }
  QString problem = QStringLiteral("forced by MITCAD_TEST_GL_FAILURE=start-view");
  if (!viewEglTestFailure()) {
    m_viewEgl->context = ViewEglContext::make(format(), problem);
  }
  if (qt != nullptr && surface != nullptr && qt->makeCurrent(surface)) {
    qt->functions()->glBindFramebuffer(GL_FRAMEBUFFER, static_cast<GLuint>(bound));
  }
  const QString why = QStringLiteral("Qt's OpenGL context is not an EGL context (platform %1, QT_XCB_GL_INTEGRATION %2)")
                          .arg(QGuiApplication::platformName(), qEnvironmentVariable("QT_XCB_GL_INTEGRATION"));
  if (m_viewEgl->context == nullptr) {
    m_viewEgl->failure = QStringLiteral("%1, and the view's own EGL context was not made: %2").arg(why, problem);
    return m_viewEgl->failure;
  }
  qInfo().noquote() << QStringLiteral("3D view: drawn in its own EGL context and read back into the window, as %1: %2")
                           .arg(why, m_viewEgl->context->description());
  return QString();
}

bool OcctViewer::bindViewEglFramebuffer(const occ::handle<OpenGl_Context>& gl) {
  // The size of Qt's framebuffer, which the frame is painted into.
  const qreal ratio = devicePixelRatioF();
  const NCollection_Vec2<int> size(std::max(1, qRound(width() * ratio)), std::max(1, qRound(height() * ratio)));
  occ::handle<OpenGl_FrameBuffer>& framebuffer = m_viewEgl->framebuffer;
  if (framebuffer.IsNull()) {
    framebuffer = new OpenGl_FrameBuffer();
  }
  if (!framebuffer->IsValid() || framebuffer->GetVPSize() != size) {
    framebuffer->Release(gl.get());
    // As Qt's framebuffer: 8-bit RGBA, depth 24, stencil 8.
    if (!framebuffer->Init(gl, size, GL_RGBA8, GL_DEPTH24_STENCIL8)) {
      return false;
    }
  }
  framebuffer->BindBuffer(gl);
  // The viewport at the framebuffer's size, as Qt sets it in its own
  // context before paintGL(): paintView() wraps the framebuffer at the
  // viewport's size (OpenGl_FrameBuffer::InitWrapper reads GL_VIEWPORT),
  // and that size is the view's. This context kept the size of the last
  // frame, so a resized window kept the old picture size, with black
  // margins or cut off, and the picks of the old size (mitcad#2422).
  framebuffer->SetupViewport(gl);
  return true;
}

void OcctViewer::readViewEglFrame(const occ::handle<OpenGl_Context>& gl) {
  const occ::handle<OpenGl_FrameBuffer>& framebuffer = m_viewEgl->framebuffer;
  if (gl.IsNull() || framebuffer.IsNull() || !framebuffer->IsValid()) {
    return;
  }
  const int frameWidth = framebuffer->GetVPSizeX();
  const int frameHeight = framebuffer->GetVPSizeY();
  if (frameWidth <= 0 || frameHeight <= 0) {
    return;
  }
  // Into a buffer of the view's, not into the painted image (mitcad#3343):
  // writing into that image (QImage::bits() detaches it) or replacing it
  // releases the texture Qt's paint engine keeps of it, and with Qt's
  // context not current Qt deletes that texture only at its next
  // makeCurrent(), in ~ViewGlCurrent, right after the switch back from
  // EGL to GLX, where the reported session ended in the driver.
  std::vector<uchar>& pixels = m_viewEgl->pixels;
  pixels.resize(static_cast<std::size_t>(frameWidth) * static_cast<std::size_t>(frameHeight) * 4U);
  framebuffer->BindReadBuffer(gl);
  gl->core11fwd->glReadBuffer(GL_COLOR_ATTACHMENT0);
  gl->core11fwd->glPixelStorei(GL_PACK_ALIGNMENT, 4);
  gl->core11fwd->glPixelStorei(GL_PACK_ROW_LENGTH, 0);
  gl->core11fwd->glReadPixels(0, 0, frameWidth, frameHeight, GL_RGBA, GL_UNSIGNED_BYTE, pixels.data());
  framebuffer->BindBuffer(gl);
  m_viewEgl->pixelsSize = QSize(frameWidth, frameHeight);
  m_viewEgl->pending = true;
}

void OcctViewer::takeViewEglFrame() {
  if (m_viewEgl == nullptr || !m_viewEgl->pending) {
    return;
  }
  m_viewEgl->pending = false;
  const QSize size = m_viewEgl->pixelsSize;
  const std::size_t row = static_cast<std::size_t>(size.width()) * 4U;
  if (size.isEmpty() || m_viewEgl->pixels.size() < row * static_cast<std::size_t>(size.height())) {
    return;
  }
  QImage& frame = m_viewEgl->frame;
  if (frame.size() != size || frame.format() != QImage::Format_RGBA8888) {
    frame = QImage(size, QImage::Format_RGBA8888);
  }
  if (frame.isNull()) {
    return;
  }
  // bits() detaches the image, so that Qt uploads it again when painted;
  // its old texture goes now, in Qt's context.
  uchar* out = frame.bits();
  const qsizetype line = frame.bytesPerLine();
  const uchar* in = m_viewEgl->pixels.data();
  // OpenGL's rows go up from the bottom, the image's down from the top.
  for (int y = 0; y < size.height(); ++y) {
    std::memcpy(out + y * line, in + static_cast<std::size_t>(size.height() - 1 - y) * row, row);
  }
  frame.setDevicePixelRatio(devicePixelRatioF());
}
#endif

void OcctViewer::paintGL() {
  // After a graphics reset the view could not recover from (mitcad#5587):
  // nothing is drawn, and the view's own EGL context is not made current
  // either.
  if (m_glLostForGood) {
    return;
  }
  // When it was drawn, for the frame swap's line (mitcad#5649).
  const qint64 drawingBegan = frameClockNs();
  const auto drawingEnded =
      qScopeGuard([this, drawingBegan] { m_frameDrawing = FrameDrawing{drawingBegan, frameClockNs()}; });
  // A hang inside the view's frame names it in the hang's line.
  const HangWatchdog::UiStep step(QStringLiteral("3D view frame"));
#ifdef MITCAD_OCCT_EGL
  if (m_viewEgl != nullptr && m_viewEgl->context != nullptr) {
    // Qt on X11 with GLX (mitcad#2292): OCCT draws in the view's own EGL
    // context, and the frame read back from it is painted into Qt's
    // framebuffer, which Qt composes into the window with GLX.
    {
      const ViewGlCurrent current(*this);
      if (!current.ok()) {
        reportGlFailure(QStringLiteral("the view's own EGL context could not be made current (eglMakeCurrent)"));
        return;
      }
      const quint64 before = m_framesDrawn;
      paintView();
      if (m_framesDrawn != before && m_glAttached && !m_view->Window().IsNull()) {
        readViewEglFrame(glContextOf(m_view));
      }
    }
    // Qt's context current again: the frame read into the image painted.
    takeViewEglFrame();
    if (!m_viewEgl->frame.isNull()) {
      QPainter painter(this);
      painter.setCompositionMode(QPainter::CompositionMode_Source);
      painter.drawImage(QPointF(0.0, 0.0), m_viewEgl->frame);
    }
    return;
  }
#endif
  paintView();
  if (diagGlFinish() && context() != nullptr && QOpenGLContext::currentContext() == context()) {
    context()->functions()->glFinish();
  }
}

void OcctViewer::fitQtViewport() {
  QOpenGLContext* qt = context();
  if (qt == nullptr || QOpenGLContext::currentContext() != qt) {
    return;
  }
  QOpenGLFunctions* gl = qt->functions();
  GLint bound = 0;
  gl->glGetIntegerv(GL_FRAMEBUFFER_BINDING, &bound);
  if (bound <= 0) {
    return; // no framebuffer object bound: nothing of Qt's to fit
  }
  GLint viewport[4] = {};
  gl->glGetIntegerv(GL_VIEWPORT, viewport);
  const QSize given(viewport[2], viewport[3]);
  ViewportFit& fit = m_viewportFit;
  if (bound == fit.framebuffer && !fit.fitted.isEmpty() && given == fit.fitted) {
    return; // fitted already (a second call in the same frame)
  }
  if (bound != fit.framebuffer || given != fit.viewport) {
    // Qt made its framebuffer again or set another viewport (a resize, a
    // move to a screen with another scale): its size read again.
    fit.framebuffer = bound;
    fit.viewport = given;
    fit.fitted = fittedViewport(given, boundFramebufferSize(*qt)).value_or(QSize());
  }
  if (fit.fitted.isEmpty()) {
    return;
  }
  gl->glViewport(viewport[0], viewport[1], fit.fitted.width(), fit.fitted.height());
  if (fit.logged != given) {
    // Info the first time, for a user's report; each later new size as
    // debug (a live resize at a fractional scale gives many).
    const QString line = viewportFitLine(given, fit.fitted, devicePixelRatioF());
    if (fit.logged.isEmpty()) {
      qInfo().noquote() << line;
    } else {
      qDebug().noquote() << line;
    }
    fit.logged = given;
  }
}

void OcctViewer::paintView() {
  if (diagNoViewGl()) {
    // Only Qt's framebuffer, cleared to grey (MITCAD_DIAG_NO_VIEW_GL).
    if (context() != nullptr && QOpenGLContext::currentContext() == context()) {
      QOpenGLFunctions* gl = context()->functions();
      gl->glClearColor(0.5F, 0.5F, 0.5F, 1.0F);
      gl->glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    }
    return;
  }
  // Lost until MitCad restarts (mitcad#5587): no OpenGL call at all.
  if (m_glLostForGood) return;
  if (!m_documentVisible) return;
  if (m_glAttachFailed) {
    // The last attach failed (mitcad#2125): nothing is drawn until one
    // succeeds, and each frame tries again.
    initializeGL();
    return;
  }
  if (m_view->Window().IsNull()) {
    return;
  }
  // A graphics driver reset (mitcad#3319), looked for before each frame:
  // nothing is drawn with a lost context; the view is rebuilt through the
  // attach path once its context works (the design, the selection, the
  // camera and the undo history are not the context's and stay).
  if (m_glAttached) {
    if (m_glReset.reason.isEmpty()) {
      bool lost = false;
      const QString reason = glResetFound(lost);
      if (!reason.isEmpty()) {
        noteGlReset(reason, lost ? context() : nullptr);
        // Every open design's recovery copy, before anything else is tried
        // (mitcad#5587).
        emit graphicsReset();
      }
    }
    if (!m_glReset.reason.isEmpty()) {
      rebuildAfterGlReset();
      return;
    }
  }
  // A change to sketch entities not yet in their batches (mitcad#5257: a
  // dash laid again for the new zoom, a copy through the bodies restyled).
  syncSketchBatches();
  m_painting = true;
  struct Painted {
    bool& painting;
    ~Painted() { painting = false; }
  } painted{m_painting};
  // The first frame after a window selection was applied (mitcad#670),
  // logged once the frame is done (after "frame").
  struct WindowShown {
    OcctViewer& viewer;
    ~WindowShown() {
      if (viewer.m_windowShowPending && viewer.m_windowClock.isValid()) {
        qDebug().noquote() << QStringLiteral("Timing window selection shown: %1 ms")
                                  .arg(static_cast<double>(viewer.m_windowClock.nsecsElapsed()) / 1.0e6, 0, 'f', 2);
        viewer.m_windowClock.invalidate();
      }
      viewer.m_windowShowPending = false;
    }
  } windowShown{*this};
  // The first frame after an open (logFirstFrame, mitcad#878), logged once
  // the frame is drawn.
  struct FirstFrame {
    OcctViewer& viewer;
    bool drawn = false;
    ~FirstFrame() {
      if (drawn && !viewer.m_firstFrameOf.isEmpty() && viewer.m_firstFrameClock.isValid()) {
        qInfo().noquote() << QStringLiteral("%1: first frame %2 ms after it began")
                                 .arg(viewer.m_firstFrameOf)
                                 .arg(viewer.m_firstFrameClock.elapsed());
        viewer.m_firstFrameOf.clear();
        viewer.m_firstFrameClock.invalidate();
      }
    }
  } firstFrame{*this};
  ScopedTiming timing("frame");
  // With MITCAD_TEST_GL_FAILURE, a move to another top-level window counts
  // as Qt making the surface again on every platform (mitcad#2125): on
  // Linux the view's drawable (a helper window of its own with GLX, Qt's
  // offscreen surface or none with EGL) stays. So does a screen change of
  // the window (watchGlTestScreen).
  const bool testSurfaceRemade = (m_glAttachedTopLevel != window() || m_glTestScreenChanged) &&
                                 !qEnvironmentVariableIsEmpty("MITCAD_TEST_GL_FAILURE");
  if (m_view->Window()->NativeHandle() != occtDrawable() || testSurfaceRemade) {
    // Qt recreated its surface, e.g. after re-parenting: attach again.
    initializeGL();
    return;
  }
#ifdef _WIN32
  // OCCT draws into the framebuffer Qt bound for this frame, the one Qt
  // composes into the window (mitcad#3418): checked after each attach and
  // resize. Where it is not Qt's own or not complete, nothing is drawn
  // where it would never show, the failure is told as any other graphics
  // failure, and the check runs again at each frame until it passes (Qt
  // makes the framebuffer again at the next resize).
  if (m_qtFramebufferToCheck) {
    const QString problem = qtFramebufferProblem();
    if (!problem.isEmpty()) {
      reportGlFailure(problem);
      return;
    }
    m_qtFramebufferToCheck = false;
  }
#endif
  ++m_framesDrawn;
  firstFrame.drawn = true;
  // A frame of a live window resize, or the first after it (mitcad#2967):
  // timed to the end of the frame for the resize's log line.
  struct ResizeFrame {
    OcctViewer& viewer;
    QElapsedTimer clock;
    ~ResizeFrame() {
      if (viewer.m_liveResize.live() || viewer.m_liveResizeDone) {
        viewer.noteLiveResizeFrame(static_cast<double>(clock.nsecsElapsed()) / 1.0e6);
      }
    }
  } resizeFrame{*this, QElapsedTimer()};
  resizeFrame.clock.start();
  // A navigation's frame timing (mitcad#2967, view/NavigationTiming.hpp):
  // when this frame began and what moves the camera, before its events.
  const double frameBeganMs = static_cast<double>(m_navigationClock.nsecsElapsed()) / 1.0e6;
  const unsigned frameNavigation =
      navigationTimingKind(myMouseActiveGesture, !ViewAnimation()->IsStopped(), m_navigationState.turning());
  // The pointer moves this frame draws (MITCAD_LOG_TIMING, mitcad#2997):
  // timed on until Qt presents it.
  if (m_pointerTiming.moved.isValid()) {
    m_pointerTiming.drawnSince = m_pointerTiming.moved;
    m_pointerTiming.drawnAfterMs = static_cast<double>(m_pointerTiming.moved.nsecsElapsed()) / 1.0e6;
    m_pointerTiming.drawnMoves = m_pointerTiming.moves;
    m_pointerTiming.moved.invalidate();
    m_pointerTiming.moves = 0;
  }

  const occ::handle<OpenGl_Context> glContext = glContextOf(m_view);
  logGlBinding("before paint", this, glContext);
  // Qt has made the native context current. Synchronize OCCT's shared
  // shader manager with the wrapper that owns this view, as OCCT's context
  // activation does; native-context identity alone does not set that owner.
  glContext->ShaderManager()->SetContext(glContext.get());
#ifdef MITCAD_OCCT_EGL
  // In the view's own EGL context (mitcad#2292) OCCT draws into the view's
  // framebuffer, wrapped as Qt's is.
  const bool ownContext = m_viewEgl != nullptr && m_viewEgl->context != nullptr;
  if (ownContext && !bindViewEglFramebuffer(glContext)) {
    reportGlFailure(QStringLiteral("the view's own framebuffer was not made"));
    return;
  }
  if (!ownContext) {
    fitQtViewport();
  }
#else
  // Qt's viewport at a fractional scale (mitcad#2975): OCCT wraps the
  // framebuffer at the viewport's size, which must be the framebuffer's.
  fitQtViewport();
#endif
  occ::handle<OpenGl_FrameBuffer> framebuffer = wrapQtFramebuffer(glContext);
  if (framebuffer.IsNull()) {
    reportGlFailure(QStringLiteral("OCCT could not wrap Qt's framebuffer"));
    return;
  }

  const occ::handle<Aspect_NeutralWindow> window =
      occ::handle<Aspect_NeutralWindow>::DownCast(m_view->Window());
  NCollection_Vec2<int> oldSize;
  window->Size(oldSize.x(), oldSize.y());
  const NCollection_Vec2<int> newSize = framebuffer->GetVPSize();
  QString frameDetail;
  if (timingLogged()) {
    frameDetail = QStringLiteral("configured-msaa=%1; ray-aa=%2; scale=%3; backing=%4x%5; gpu-sync=%6")
                      .arg(m_view->RenderingParams().NbMsaaSamples)
                      .arg(m_view->RenderingParams().IsAntialiasingEnabled ? 1 : 0)
                      .arg(devicePixelRatioF()).arg(newSize.x()).arg(newSize.y())
                      .arg(qEnvironmentVariableIntValue("MITCAD_VIEWPORT_SYNC") != 0 ? 1 : 0);
    timing.setDetail(frameDetail);
  }
  // A diagnosis (MITCAD_DIAG_NO_FBO_RESIZE, mitcad#2874): OCCT keeps the
  // size it attached at, so it never makes its framebuffers again (it makes
  // them at its window's size as it draws, OpenGl_View::prepareFrameBuffers)
  // and draws its old size into Qt's framebuffer, stretched or cropped.
  const bool keepOcctSize = diagNoFboResize() && oldSize.x() > 0 && oldSize.y() > 0;
  if (newSize != oldSize && keepOcctSize) {
    // Info the first time, each later new size of Qt's as debug.
    static NCollection_Vec2<int> logged(0, 0);
    if (newSize != logged) {
      const QString line = QStringLiteral("3D view: OCCT kept at %1x%2 for Qt's %3x%4 (MITCAD_DIAG_NO_FBO_RESIZE)")
                               .arg(oldSize.x())
                               .arg(oldSize.y())
                               .arg(newSize.x())
                               .arg(newSize.y());
      if (logged.x() == 0) {
        qInfo().noquote() << line;
      } else {
        qDebug().noquote() << line;
      }
      logged = newSize;
    }
  }
  if (newSize != oldSize && !keepOcctSize) {
    // A resize keeps the framing of what the view shows (mitcad#1000): its
    // centre (OCCT keeps the camera's) and the height it shows. OCCT keeps
    // its scale, the shorter side, so a view that became taller than wide
    // on the way (a window being maximized or put to full screen) would
    // show another height afterwards.
    const double shownHeight = visibleHeight();
    if (oldSize.x() > 0 && oldSize.y() > 0) {
      // A size step of a live window resize (mitcad#2967,
      // view/LiveResize.hpp), logged once it rests (endLiveResize); drawn
      // with the samples kLiveResizeWithoutSamples gives (the view's own,
      // mitcad#2874).
      if (m_liveResize.step(m_navigationClock.elapsed())) {
        const int samples = liveResizeSamples(m_configuredSamples, liveResizeWithoutSamples());
        m_view->ChangeRenderingParams().NbMsaaSamples = samples;
        // Info, so that the log a user sends shows a resize that never
        // ended (a frame that stalled in the driver).
        qInfo().noquote() << QStringLiteral("View resize: began from %1x%2 to %3x%4, drawn with %5 sample(s) "
                                            "until the size rests")
                                 .arg(oldSize.x())
                                 .arg(oldSize.y())
                                 .arg(newSize.x())
                                 .arg(newSize.y())
                                 .arg(samples);
      }
      m_liveResizeTimer->start();
    }
    window->SetSize(newSize.x(), newSize.y());
    m_view->MustBeResized();
#ifdef MITCAD_OCCT_EGL
    // A surfaceless EGL view's resize made OCCT a framebuffer of its own
    // and bound it (OpenGl_Window::init): Qt's again for this frame, or the
    // view's own in its own context (mitcad#2292).
    if (ownContext) {
      bindViewEglFramebuffer(glContext);
    } else {
      context()->functions()->glBindFramebuffer(GL_FRAMEBUFFER, defaultFramebufferObject());
      fitQtViewport();
    }
    framebuffer = wrapQtFramebuffer(glContext);
    if (framebuffer.IsNull()) {
      reportGlFailure(QStringLiteral("OCCT could not wrap Qt's framebuffer after a resize"));
      return;
    }
#endif
    if (oldSize.x() > 0 && oldSize.y() > 0 && shownHeight > 0.0 && std::isfinite(shownHeight)) {
      setVisibleHeight(*m_view->Camera(), shownHeight);
      noteCameraCause(CameraCause::Resize); // live MCP's camera resource (mitcad#3224)
    }
    m_view->Invalidate();
    // Logged once the view rests (logCamera): a dragged frame resizes in
    // many steps.
    m_resizeToLog = true;
    m_restTimer->start();
  }
  if (m_sizesToCheck) {
    // A frame drawn since the widget was resized: its sizes are logged once
    // the view rests (logViewSizes), also when OCCT's did not follow.
    m_sizesToCheck = false;
    m_sizesToLog = true;
    m_restTimer->start();
  }

  // Not in a frame the system asks for while an open's step lets the event
  // loop turn (mitcad#5372): the open makes its own fit or home view first.
  if (m_fitPending && !BusyTurns::active()) {
    applyPendingFit();
  }

  // The wheel's zoom glides on (mitcad#3367), before anything else of this
  // frame moves the camera: the pending fit above ends it.
  stepWheelGlide();
  // A 3D mouse moves the camera by the time since its last frame
  // (mitcad#951, view/SpaceMouseView.cpp).
  stepSpaceMouse();
  // Live MCP's camera stream: the latest pose sent since the last frame
  // (mitcad#3224, view/CameraMotionView.cpp).
  stepCameraMotion();
  // A trackpad orbit glides to where its scroll has got to.
  stepScrollGlide();
  // View › Turntable turns the camera by the time since its last frame
  // (mitcad#3249, view/LiveTurntableView.cpp).
  stepTurntable();

  m_view->InvalidateImmediate();
  // What the frame draws, for the UI tests' slow steps (StepTimings,
  // mitcad#5877): the whole scene again (a display, a camera, a pick place
  // search that cleared a hover, sceneChanged) or the kept scene with what
  // is drawn over it (a hover's highlight, a preview's immediate layer).
  timing.setStepPart(m_view->IsInvalidated() ? "frame of the whole scene" : "frame over the kept scene");
  // Where a slow frame's time goes (mitcad#5714): the picking before the
  // redraw, the redraw, and the shader programs made in it (a look drawn for
  // the first time compiles its own).
  const qint64 eventsBegan = frameClockNs();
  const int programsBefore = timingLogged() ? static_cast<int>(glContext->ShaderManager()->ShaderPrograms().Size()) : 0;
  m_frameRedraw = FrameDrawing();
  // An exception escaping a Qt event handler terminates the application, so
  // a failing view operation is logged and the frame skipped instead.
  try {
    FlushViewEvents(m_context, m_view, true);
    if (timingLogged() && m_frameRedraw.began >= eventsBegan && m_frameRedraw.ended >= m_frameRedraw.began) {
      timing.setDetail(frameDetail +
                       QStringLiteral("; before the redraw %1 ms, redraw %2 ms, %3 shader programs made, %4")
                           .arg(static_cast<double>(m_frameRedraw.began - eventsBegan) / 1.0e6, 0, 'f', 1)
                           .arg(static_cast<double>(m_frameRedraw.ended - m_frameRedraw.began) / 1.0e6, 0, 'f', 1)
                           .arg(static_cast<int>(glContext->ShaderManager()->ShaderPrograms().Size()) - programsBefore)
                           .arg(m_frameWhole ? QStringLiteral("whole scene") : QStringLiteral("kept scene")));
    }
    if (PressedMouseButtons() == Aspect_VKeyMouse_NONE && !m_navigationState.buttons()) {
      m_pointerInputPending = false;
      applyDeferredShiftRelease(); // the Shift+click picked (mitcad#2189)
    }
  } catch (const Standard_Failure& failure) {
    qWarning() << "OCCT view event failed:" << failure.what();
  } catch (const std::exception& failure) {
    // A click on the cube turns the view here (mitcad#773).
    qWarning() << "OCCT view event failed:" << failure.what();
  }
  // The first frame after another view let go of its context
  // (mitcad#5171): what it left read, with OCCT's context still current.
  if (m_otherViewGone != 0) {
    checkAfterOtherViewGone();
  }
  if (m_wheelGlide.active() && !m_wheelGlideCamera.IsNull()) {
    // The camera as this frame left it, the wheel's glide step included: a
    // camera moved otherwise before the next frame ends the glide
    // (stepWheelGlide, mitcad#3367).
    m_wheelGlideCamera->Copy(m_view->Camera());
  }
  if (m_compositionPending) {
    m_compositionPending = false;
    logComposition();
  }
  if (m_glFailureTold) {
    // A graphics failure (reportGlFailure) is over; a new one is told again.
    m_glFailureTold = false;
    qInfo().noquote() << QStringLiteral("3D view: drawn again after a graphics failure");
  }
  if (m_context->DetectedOwner() != m_hoveredOwner) {
    m_hoveredOwner = m_context->DetectedOwner();
    m_hoveredPoint.reset();
    logCommandHover(); // in which colour, for UI tests (mitcad#3180)
    emit hovered(itemFor(m_hoveredOwner).value_or(SelectionItem()));
    // Create Sketch's plane under the pointer marked (mitcad#3231), shown
    // from the next frame.
    updatePlaneHoverCue();
    // Move/Copy's point a click takes marked (mitcad#3544).
    updatePointHoverCue();
  }
  // Shaded with Hidden Edges on Hover's body under the pointer (mitcad#5160):
  // also when a navigation starts or ends over the same owner.
  updateHoverReveal();
  // The point under the mouse on it (mitcad#417), once per move of the
  // mouse over the view: a frame drawn for anything else (a preview) after
  // the mouse left keeps the last detection, which is no hover any more.
  // Not during a navigation (mitcad#3481): the detection is the one from
  // before it, which the hover picks again once it ended.
  if (!m_hoveredOwner.IsNull() && m_hoverMoved && !hoverHeldBack()) {
    m_hoverMoved = false;
    const std::optional<std::array<double, 3>> point = pickedPoint(m_hoveredOwner);
    if (point && point != m_hoveredPoint) {
      m_hoveredPoint = point;
      // The mark of the point a click takes follows the mouse over a face
      // (mitcad#4114: Measure's Points on Faces); a vertex's or a circle's
      // centre's stays where it is.
      if (!m_pointPickInput.isEmpty()) {
        updatePointHoverCue();
      }
      if (std::optional<SelectionItem> item = itemFor(m_hoveredOwner)) {
        item->at = point;
        emit hoverMoved(*item);
      }
    }
  }
  // The camera is logged once it has kept still for a moment.
  const occ::handle<Graphic3d_Camera>& current = m_view->Camera();
  // The field of view too: a lens change moves what is drawn as a camera
  // move does (cameraChanges, mitcad#2997).
  const QString key = QStringLiteral("%1 %2 %3 %4 %5 %6")
                          .arg(vectorText(current->Eye().XYZ()), vectorText(current->Center().XYZ()),
                               vectorText(current->Up().XYZ()))
                          .arg(current->Scale())
                          .arg(int(current->ProjectionType()))
                          .arg(current->FOVy());
  bool cameraChangedNow = false;
  if (key != m_restingCamera) {
    m_restingCamera = key;
    ++m_cameraChanges;
    m_restTimer->start();
    // A wheel burst or a gesture lasts until the camera keeps still.
    m_navigationState.cameraMoved(m_navigationClock.elapsed());
    // What moved it, for live MCP's camera resource (mitcad#3224): what was
    // noted for this frame, else a command or an animation.
    m_cameraCauseShown = m_cameraCauseNoted.value_or(CameraCause::Command);
    m_cameraCauseShownConnection = m_cameraCauseNoted ? m_cameraCauseNotedConnection : QString();
    cameraChangedNow = true;
  }
  // Every drawn frame takes what was noted: a note that moved nothing does
  // not name a later change.
  m_cameraCauseNoted.reset();
  m_cameraCauseNotedConnection.clear();
  // Whether this frame is part of a navigation, before what follows the
  // camera asks: the last frame after a release, an animation's end or the
  // quiet time ends it (navigationFinished). A frame of a navigation under
  // way is timed first (mitcad#2967): the frame that starts one is not
  // counted, as in its frame count.
  if (m_navigationState.active()) {
    m_navigationTiming.frame(frameBeganMs, static_cast<double>(resizeFrame.clock.nsecsElapsed()) / 1.0e6,
                             frameNavigation);
  }
  updateNavigation();
  startPickTrees();
  emit viewChanged();
  // Also when a stream of poses began or ended without moving the camera:
  // the camera resource's `motion` follows (mitcad#3224).
  if (cameraChangedNow || m_cameraStatePending) {
    m_cameraStatePending = false;
    emit cameraChanged(); // at most once per frame (mitcad#3224)
  }
  // Optional diagnostic fence: include completion of this context's GPU
  // work in paint duration, excluding Qt composition and presentation.
  if (timingLogged() && qEnvironmentVariableIntValue("MITCAD_VIEWPORT_SYNC") != 0) {
#ifdef MITCAD_OCCT_EGL
    if (ownContext) {
      glContext->core11fwd->glFinish(); // the view's own context (mitcad#2292)
    } else {
      context()->functions()->glFinish();
    }
#else
    context()->functions()->glFinish();
#endif
  }
}

void OcctViewer::updateNavigation() {
  if (!m_documentVisible) return;
  const qint64 now = m_navigationClock.elapsed();
  const ViewNavigation::Change change = m_navigationState.update(now, !ViewAnimation()->IsStopped());
  const int left = m_navigationState.quietLeft(now);
  if (left > 0) {
    m_navigationTimer->start(left);
  }
  if (change == ViewNavigation::Change::Started) {
    m_navigationFirstFrame = m_framesDrawn;
    m_navigationRepaints = 0;
    m_navigationRepainted.clear();
    m_navigationPrintOverlays = 0;
    m_navigationTiming.start();
    for (const QPointer<ViewPaintLayer>& layer : m_paintLayers) {
      if (layer) {
        layer->takePaints(); // counted from here
      }
    }
  }
  if (change == ViewNavigation::Change::Ended) {
    // Its frames' rate, longest frame and slowest draw at the view's drawn
    // size and samples (mitcad#2967, GitHub mitcad/Mitcad#980: the pan and
    // orbit timing of a report's own hardware), before the line below.
    int drawnWidth = 0;
    int drawnHeight = 0;
    if (!m_view->Window().IsNull()) {
      m_view->Window()->Size(drawnWidth, drawnHeight);
    }
    const QString timing = m_navigationTiming.line(QSize(drawnWidth, drawnHeight),
                                                   m_view->RenderingParams().NbMsaaSamples);
    if (!timing.isEmpty()) {
      qDebug().noquote() << timing;
    }
    // For UI tests (app/COMMANDS.md, "Logs that UI tests read"): what the
    // navigation cost besides the view's own frames (mitcad#768).
    QString line = QStringLiteral("View navigation: %1 frame(s), %2 repaint(s) of widgets over the view")
                       .arg(m_framesDrawn - m_navigationFirstFrame)
                       .arg(m_navigationRepaints);
    if (!m_navigationRepainted.isEmpty()) {
      line += QStringLiteral(" (%1)").arg(m_navigationRepainted.join(QStringLiteral(", ")));
    }
    // The drawings over the view it draws itself (mitcad#2296), painted
    // with its frames: "sketch overlay painted 12 time(s) by the view"; as
    // widgets over the view after the view's path failed (mitcad#2406):
    // "sketch overlay painted 12 time(s) as a widget over the view".
    for (const QPointer<ViewPaintLayer>& layer : m_paintLayers) {
      if (layer && layer->isShown()) {
        line += QStringLiteral(", %1 painted %2 time(s) %3")
                    .arg(layer->name())
                    .arg(layer->takePaints())
                    .arg(layer->drawnByView() ? QStringLiteral("by the view")
                                              : QStringLiteral("as a widget over the view"));
      }
    }
    if (!m_loggedPrintOverlay.isEmpty() && m_loggedPrintOverlay != QStringLiteral("Print overlay: none")) {
      line += QStringLiteral(", Print Analysis overlay set %1 time(s)").arg(m_navigationPrintOverlays);
    }
    qDebug().noquote() << line;
    // A Cursor orbit's marker goes with it; a fixed center's stays.
    if (!m_orbitCenter && m_orbitMarkerAt) {
      showOrbitMarker(std::nullopt);
    }
    // The hover held back during it, where the pointer rests (mitcad#3481).
    resumeHover();
    emit navigationFinished();
  }
}

void OcctViewer::navigationStep() {
  const qint64 now = m_navigationClock.elapsed();
  m_navigationState.stepped(now);
  m_navigationTimer->start(m_navigationState.quietLeft(now));
}

void OcctViewer::endLiveResize() {
  // The view's size rested (mitcad#2967): drawn again in full with its
  // samples; the frame that does it logs the resize (noteLiveResizeFrame).
  const std::optional<LiveResize::Summary> summary = m_liveResize.rest();
  if (!summary) {
    return;
  }
  m_liveResizeDone = summary;
  m_view->ChangeRenderingParams().NbMsaaSamples = m_configuredSamples;
  m_view->Invalidate();
  requestFrame();
}

void OcctViewer::cancelLiveResize() {
  // The view hidden in its tab (mitcad#2967): its samples back, no line.
  if (m_liveResizeTimer != nullptr) {
    m_liveResizeTimer->stop();
  }
  if (m_liveResize.live()) {
    m_liveResize.cancel();
    m_view->ChangeRenderingParams().NbMsaaSamples = m_configuredSamples;
    m_view->Invalidate();
  }
  m_liveResizeDone.reset();
}

void OcctViewer::noteLiveResizeFrame(double milliseconds) {
  if (m_liveResize.live()) {
    m_liveResize.frameDrawn(milliseconds);
    return;
  }
  if (!m_liveResizeDone) {
    return;
  }
  // The first frame after the resize: whether it drew the whole view again,
  // at the view's size, and with which samples.
  const LiveResize::Summary summary = *m_liveResizeDone;
  m_liveResizeDone.reset();
  int drawnWidth = 0;
  int drawnHeight = 0;
  if (!m_view->Window().IsNull()) {
    m_view->Window()->Size(drawnWidth, drawnHeight);
  }
  const qreal ratio = devicePixelRatioF();
  const QSize device(std::max(1, qRound(width() * ratio)), std::max(1, qRound(height() * ratio)));
  qInfo().noquote() << liveResizeLine(summary, liveResizeSamples(m_configuredSamples, liveResizeWithoutSamples()),
                                      QSize(drawnWidth, drawnHeight), m_view->RenderingParams().NbMsaaSamples,
                                      milliseconds, device);
}

// ---------------------------------------------------------------------------
// Input

NCollection_Vec2<int> OcctViewer::toDevicePixels(const QPointF& point) const {
  const qreal ratio = devicePixelRatioF();
  return NCollection_Vec2<int>(qRound(point.x() * ratio), qRound(point.y() * ratio));
}

std::optional<gp_Pnt2d> OcctViewer::sketchPlanePoint(const QPointF& position) const {
  const NCollection_Vec2<int> pixel = toDevicePixels(position);
  double x = 0, y = 0, z = 0, dx = 0, dy = 0, dz = 0;
  m_view->ConvertWithProj(pixel.x(), pixel.y(), x, y, z, dx, dy, dz);
  const gp_XYZ from(x, y, z);
  const gp_XYZ direction(dx, dy, dz);
  const gp_XYZ normal = m_sketchPlane.Direction().XYZ();
  const double along = direction.Dot(normal);
  if (std::abs(along) < 1e-9) {
    return std::nullopt; // looking along the sketch plane
  }
  const gp_XYZ origin = m_sketchPlane.Location().XYZ();
  const gp_XYZ hit = from + direction * ((origin - from).Dot(normal) / along);
  return gp_Pnt2d((hit - origin).Dot(m_sketchPlane.XDirection().XYZ()),
                  (hit - origin).Dot(m_sketchPlane.YDirection().XYZ()));
}

// While a sketch tool is active, the left button belongs to it, not to
// OCCT, except on the orientation cube.
Aspect_VKeyMouse OcctViewer::viewButtons(Qt::MouseButtons buttons) const {
  return toVKeyMouse(m_sketchInput && !m_cubePress ? (buttons & ~Qt::LeftButton) : buttons);
}

// Cube and F4 drags use separate synthetic flags, so custom F4 actions
// cannot replace the cube's orbit gesture.
// The middle button held after a right tap (mitcad#3138) has a flag of its
// own too: a tap ends as another button comes, so it goes with the middle
// button alone.
Aspect_VKeyFlags OcctViewer::viewFlags(Qt::KeyboardModifiers modifiers) const {
  if (m_middleTapBound && m_middleRight.tapped()) {
    return kMiddleTap;
  }
  return m_f4Press ? kF4Drag : m_cubePress ? kCubeDrag : toVKeyFlags(modifiers);
}

void OcctViewer::setSketchInput(bool enabled, const QString& toolIcon, bool construction) {
  m_sketchInput = enabled;
  m_sketchHintKeyNavigation = false; // a 2D sketch tool sets it after (mitcad#4771)
  m_sketchToolIcon = enabled ? toolIcon : QString();
  m_sketchSnapping = false;
  m_sketchConstruction = enabled && construction;
  updateCursor(true);
}

void OcctViewer::setSketchConstruction(bool construction) {
  if (m_sketchInput && construction != m_sketchConstruction) {
    m_sketchConstruction = construction;
    updateCursor(true);
  }
}

void OcctViewer::setSketchSnapping(bool snapping) {
  if (m_sketchInput && snapping != m_sketchSnapping) {
    m_sketchSnapping = snapping;
    updateCursor(false);
  }
}

void OcctViewer::setSketchEditing(bool editing) {
  if (editing == m_sketchEditing) {
    return;
  }
  m_sketchEditing = editing;
  updateCursor(true);
  updateHoverReveal(); // none while a sketch is edited (mitcad#5160)
}

void OcctViewer::setDragCursor(bool shown) {
  if (shown != m_dragCursor) {
    m_dragCursor = shown;
    updateCursor(false);
  }
}

void OcctViewer::setHandCursor(HandCursor hand) {
  if (hand != m_handCursor) {
    m_handCursor = hand;
    updateCursor(false);
  }
}

void OcctViewer::setHighContrastPointer(bool on) {
  if (on == m_highContrastPointer) {
    return;
  }
  m_highContrastPointer = on;
  if (m_sketchInput || sketchPenShown()) {
    updateCursor(true);
    return;
  }
  updateCursor(false);
  logViewCursor();
}

void OcctViewer::setSketchPenPointer(bool on) {
  if (on == m_sketchPenPointer) {
    return;
  }
  m_sketchPenPointer = on;
  // Only a sketch being edited without a tool shows the change.
  updateCursor(m_sketchEditing && !m_sketchInput);
}

void OcctViewer::setSketchPrecisionCross(bool on) {
  if (on == m_sketchPrecisionCross) {
    return;
  }
  m_sketchPrecisionCross = on;
  // Only a running sketch tool shows the change; its overlay draws the
  // badges beside the arrow, or no more (mitcad#4442).
  updateCursor(m_sketchInput);
  if (m_sketchInput) {
    // The sketch overlays are the view's children.
    for (QWidget* child : findChildren<QWidget*>(QString(), Qt::FindDirectChildrenOnly)) {
      child->update();
    }
  }
}

void OcctViewer::updateCursor(bool log) {
  ViewCursorState state;
  state.sketchInput = m_sketchInput;
  state.toolIcon = m_sketchToolIcon;
  state.snapping = m_sketchSnapping;
  state.construction = m_sketchInput && m_sketchConstruction;
  state.hand = m_handCursor == HandCursor::Closed ? ViewHand::Closed
               : m_handCursor == HandCursor::Open ? ViewHand::Open
                                                  : ViewHand::None;
  state.drag = m_dragCursor;
  state.highContrast = m_highContrastPointer;
  state.sketchEditing = m_sketchEditing;
  state.sketchPen = m_sketchPenPointer;
  state.sketchCross = m_sketchPrecisionCross;
  setCursor(viewCursor(state, devicePixelRatioF()));
  if (!log) {
    return;
  }
  if (sketchPenShown()) {
    logSketchPen(); // mitcad#3609
    return;
  }
  if (!m_sketchInput) {
    // The sketch's cursor gave way to the view's arrow (the high-contrast
    // one with its own line, mitcad#3368).
    if (m_highContrastPointer) {
      logViewCursor();
    } else {
      qDebug().noquote() << QStringLiteral("Sketch cursor: arrow");
    }
    return;
  }
  if (!m_sketchPrecisionCross) {
    // A sketch tool with Sketch precision cross off (mitcad#4442): the
    // view's idle arrow; the sketch overlay draws the badges beside it.
    qDebug().noquote() << QStringLiteral("Sketch cursor: arrow, icon %1%2%3")
                              .arg(m_sketchToolIcon.isEmpty() ? QStringLiteral("none") : m_sketchToolIcon,
                                   m_highContrastPointer ? QStringLiteral(", high contrast") : QString(),
                                   m_sketchConstruction ? QStringLiteral(", construction") : QString());
    return;
  }
  const QCursor shown = cursor();
  const QSizeF size = shown.pixmap().deviceIndependentSize();
  qDebug().noquote() << QStringLiteral("Sketch cursor: bitmap %1x%2, hot spot %3,%4, ratio %5, icon %6%7%8")
                            .arg(qRound(size.width()))
                            .arg(qRound(size.height()))
                            .arg(shown.hotSpot().x())
                            .arg(shown.hotSpot().y())
                            .arg(devicePixelRatioF())
                            .arg(m_sketchToolIcon.isEmpty() ? QStringLiteral("none") : m_sketchToolIcon,
                                 m_highContrastPointer ? QStringLiteral(", high contrast") : QString(),
                                 m_sketchConstruction ? QStringLiteral(", construction") : QString());
}

bool OcctViewer::sketchPenShown() const {
  return m_sketchEditing && m_sketchPenPointer && !m_sketchInput && m_handCursor == HandCursor::None &&
         !m_dragCursor;
}

void OcctViewer::logSketchPen() const {
  const QCursor shown = cursor();
  const QPixmap pixmap = shown.pixmap();
  const QSizeF size = pixmap.deviceIndependentSize();
  qDebug().noquote() << QStringLiteral("Sketch cursor: pen, hot spot %1,%2, %3x%4, ratio %5, %6x%7 device pixels%8")
                            .arg(shown.hotSpot().x())
                            .arg(shown.hotSpot().y())
                            .arg(qRound(size.width()))
                            .arg(qRound(size.height()))
                            .arg(devicePixelRatioF())
                            .arg(pixmap.width())
                            .arg(pixmap.height())
                            .arg(m_highContrastPointer ? QStringLiteral(", high contrast") : QString());
}

void OcctViewer::logViewCursor() const {
  if (sketchPenShown()) {
    logSketchPen();
    return;
  }
  const QCursor shown = cursor();
  if (shown.shape() != Qt::BitmapCursor) {
    // The hand and the move cursor stay the system's.
    qDebug().noquote() << QStringLiteral("3D view cursor: %1")
                              .arg(m_handCursor != HandCursor::None ? QStringLiteral("hand")
                                   : m_dragCursor                   ? QStringLiteral("move")
                                                                    : QStringLiteral("arrow"));
    return;
  }
  const QPixmap pixmap = shown.pixmap();
  const QSizeF size = pixmap.deviceIndependentSize();
  qDebug().noquote() << QStringLiteral("3D view cursor: high-contrast arrow, hot spot %1,%2, %3x%4, ratio %5, %6x%7 "
                                       "device pixels")
                            .arg(shown.hotSpot().x())
                            .arg(shown.hotSpot().y())
                            .arg(qRound(size.width()))
                            .arg(qRound(size.height()))
                            .arg(devicePixelRatioF())
                            .arg(pixmap.width())
                            .arg(pixmap.height());
}

void OcctViewer::cancelPointerInteraction() {
  disarmPickList(); // a press cut off opens no pick list (mitcad#1703)
#ifdef Q_OS_MACOS
  resetMacTrackpadTouch();
#endif
  endScrollDrag();
  endPointerMove();
  endCubeNavigate(true); // a drag of the cube's Pan or Zoom (mitcad#3794)
  ResetViewInput();
  // ResetViewInput leaves pending pointer deltas and selection requests.
  // Drop those too, while keeping deliberate Fit, orientation and zoom
  // commands that a menu action may just have queued.
  for (const auto type : {AIS_ViewInputBufferType_UI, AIS_ViewInputBufferType_GL}) {
    AIS_ViewInputBuffer& input = ChangeInputBuffer(type);
    input.IsNewGesture = true;
    // Keep the tool until the next frame: an empty rubber-band tool
    // removes its rectangle, while a picking tool would leave it shown.
    input.Selection.Points.Clear();
    input.Selection.Scheme = AIS_SelectionScheme_UNKNOWN;
    input.Selection.ToApplyTool = false;
    input.Panning = {};
    input.OrbitRotation = {};
    input.ViewRotation = {};
    input.ZRotate = {};
    input.Dragging = {};
    input.Dragging.ToAbort = true;
  }
  m_cubePress = false;
  m_f4Press = false;
  m_middleHome.cancel(); // no home view from a cut-off double-click (mitcad#2663)
  m_middleRight.cancel(); // nor a right tap's zoom (mitcad#3138)
  // Nor the left and the right button's drag (mitcad#3864): a button of it
  // still held stays its own until it goes up.
  m_leftRight.cancel();
  m_middleClickAt.reset(); // nor a preset's middle click
  m_middleClickOnModel.reset(); // nor its double-click's fit (mitcad#3397)
  if (m_gesture.armed()) {
    cancelMouseGesture("the view's input was cut off"); // nor a mouse gesture's command (mitcad#3225)
  }
  resetOrbitWrap();
  m_panRemainder = {};
  m_cubeClick = false;
  m_windowPick = false;
  m_windowSelecting = false;
  restoreWindowDecided();
  m_orbitKey = false;
  m_buttonKeys.reset();
  m_scrollRefused = false;
  m_navigationState.setButtons(false);
  m_pointerInputPending = false;
  applyDeferredShiftRelease();
  if (m_dragItem) {
    endOccurrenceDrag(QPointF(), true);
  }
  endPlaneDrag(true); // a command's drag on its plane chooses nothing (mitcad#3997)
  requestFrame();
}

bool OcctViewer::pointerInteractionHeld() const {
  return m_orbitKey || m_cubePress || m_f4Press || m_dragItem || m_planeDragHeld || m_scrollDragging ||
         m_scrollRefused || m_pointerMove ||
         m_cubeNavigate || m_buttonKeys || m_navigationState.buttons() ||
         PressedMouseButtons() != Aspect_VKeyMouse_NONE || m_leftRight.engaged();
}

void OcctViewer::deactivated(const QWidget* active) {
  // A floating panel's own window taking the activation (the keyboard into
  // its field) is still this window's: a drag on the view goes on, as
  // CommandSession::previewHoldRefusal counts it.
  const QWidget* host = GlassCard::hostWindow(this);
  if (active != nullptr && (active == host || GlassCard::keyboardHost(active) == host)) {
    return;
  }
  if (pointerInteractionHeld()) {
    qDebug().noquote() << QStringLiteral("View interaction cancelled: the window was deactivated");
    cancelPointerInteraction();
  }
#ifdef Q_OS_MACOS
  // The next window owns the raw contacts, even if they had not started a drag.
  resetMacTrackpadTouch();
#endif
}

void OcctViewer::buttonsReleased() {
  // The navigation ends with the next frame, which applies the last move
  // (or, when no frame comes, shortly after).
  m_navigationState.setButtons(false);
  requestFrame();
  if (!m_navigationTimer->isActive()) {
    m_navigationTimer->start(kReleaseFrameMilliseconds);
  }
}

bool OcctViewer::event(QEvent* event) {
  if (flightKeyEvent(event)) {
    return true; // a test flight's key (mitcad#6077)
  }
  if (headlessUiTest()) {
    // Reparenting and layout changes can show this widget without calling
    // setVisible(). Bypass QOpenGLWidget's surface lifecycle as well: even
    // a resize of an offscreen widget may otherwise initialize OpenGL.
    if (event->type() == QEvent::ParentChange) watchHeadlessParent();
    if (event->type() == QEvent::Resize || event->type() == QEvent::Paint) return true;
    return QWidget::event(event);
  }
  if (event->type() == QEvent::NativeGesture) {
#ifdef Q_OS_MACOS
    // The raw slide already owns this gesture. Two-finger native events
    // resume their normal path on the next change of contacts.
    if (m_macThreeFingerTracker.sliding() && m_threeFingerSlide) {
      event->accept();
      return true;
    }
#endif
    nativeGesture(static_cast<QNativeGestureEvent*>(event));
    return true;
  }
#ifdef Q_OS_MACOS
  if ((event->type() == QEvent::TouchBegin || event->type() == QEvent::TouchUpdate ||
       event->type() == QEvent::TouchEnd || event->type() == QEvent::TouchCancel) &&
      macTrackpadTouch(static_cast<QTouchEvent*>(event))) {
    return true;
  }
  if (event->type() == QEvent::Hide || event->type() == QEvent::Leave) {
    // Qt disables touch delivery on leaving the widget.
    resetMacTrackpadTouch();
  }
#endif
  if (event->type() == QEvent::Hide) {
    // Another workspace or a drawing in front of the view (mitcad#3249).
    stopTurntable(QStringLiteral("the view was hidden"));
    if (m_gesture.armed()) {
      cancelMouseGesture("the view was hidden"); // mitcad#3225
    }
  }
  // Escape during a mouse gesture is the gesture's (mitcad#3225), before
  // any shortcut on it: keyPressEvent ends the gesture.
  if (event->type() == QEvent::ShortcutOverride && m_gesture.armed() &&
      static_cast<QKeyEvent*>(event)->key() == Qt::Key_Escape) {
    event->accept();
    return true;
  }
  // And during a command's drag on its plane (mitcad#3997): keyPressEvent
  // drops the drag, the command stays.
  if (event->type() == QEvent::ShortcutOverride && m_planeDragHeld && !m_planeDragCancelled &&
      static_cast<QKeyEvent*>(event)->key() == Qt::Key_Escape) {
    event->accept();
    return true;
  }
  if (event->type() == QEvent::ShortcutOverride && m_spaceMouseWheel.duringMotion(spaceMouseNow())) {
    // Every key pressed in the view comes here first, a shortcut's too: a
    // key during a 3D mouse motion may be the driver's emulated input
    // (mitcad#1981), named in the debug log; it goes on as usual.
    const auto* key = static_cast<QKeyEvent*>(event);
    if (!key->isAutoRepeat()) {
      qDebug().noquote() << QStringLiteral("3D mouse: key %1 during a motion")
                                .arg(QKeySequence(key->keyCombination()).toString(QKeySequence::PortableText));
    }
  }
  if (event->type() == QEvent::DevicePixelRatioChange) {
    // Another screen or scale: the pick widths and the cursor for the new
    // ratio.
    m_context->SetPixelTolerance(qRound(kPickTolerance * devicePixelRatioF()));
    m_context->ClearDetected(false);
    activateAllPicking();
    if (m_sketchInput || m_highContrastPointer) {
      updateCursor(true);
    }
  }
  if (event->type() == QEvent::WindowActivate) {
    // The system's reduced motion may have changed while another window
    // was active (smoothWheelZoom, mitcad#3367): read again at the next
    // wheel step, not here. On Linux the read may start a process and wait
    // for it on this thread, which an activation must not do while other
    // input (a live 3D mouse or MCP navigation) is moving the view.
    m_reducedMotion.reset();
  }
  if (event->type() == QEvent::WindowBlocked) {
    // The release goes to the dialog: an orbit or a window selection in
    // progress ends here, without a pick.
    cancelPointerInteraction();
  }
  if (event->type() == QEvent::WindowDeactivate) {
    // Another window took the activation (Cmd-Tab, Mission Control, another
    // application's panel): the release and the keys' releases go there
    // (mitcad#1573). Qt has made the new window the active one already.
    deactivated(QApplication::activeWindow());
  }
  if (event->type() == QEvent::FocusOut) {
    // The keyboard went elsewhere (a panel's field, mitcad#338): F4's
    // release goes there too, so F4 counts as up, and the next left press
    // picks (mitcad#1573). A drag in progress goes on.
    m_orbitKey = false;
    // A pointer move gesture ends (mitcad#2784): its keys' releases go
    // elsewhere now.
    endPointerMove();
  }
  if (event->type() == QEvent::Leave) {
    endPointerMove(); // out of the view (mitcad#2784)
    emit pointerLeft(); // mitcad#1196
    // The revealed body ends with the pointer out of the view (mitcad#5160),
    // also when the last move in it is still to be detected (a quick move
    // out), until the pointer moves in the view again. The UI tests' posted
    // moves send a Leave only when the pointer goes to another widget
    // (TestDriver::sendMouse, the leave-widget step).
    // (An Enter is not enough: the hover still names what the pointer left.)
    m_pointerOutside = true;
    updateHoverReveal();
  }
  if (event->type() == QEvent::Leave && m_hoveredPoint) {
    // Out of the view (to a panel): the point is under the mouse no more.
    // A move still to be drawn is not dropped: posted input (a UI test in
    // a session without a cursor) gets a Leave right after each move,
    // before the frame that detects it.
    m_hoveredPoint.reset();
    emit hoverMoved(SelectionItem());
  }
  // The Center of Mass marker's tooltip (mitcad#1094, view/CenterOfMassView.cpp).
  if (event->type() == QEvent::ToolTip) {
    const auto* help = static_cast<QHelpEvent*>(event);
    if (centerOfMassToolTip(help->pos(), help->globalPos())) {
      return true;
    }
    // A Point Cloud Deviation's point: its distance (mitcad#2240).
    if (deviationToolTip(help->pos(), help->globalPos())) {
      return true;
    }
    // A Thickness Analysis' face: the wall behind it (mitcad#2639).
    if (thicknessToolTip(help->pos(), help->globalPos())) {
      return true;
    }
    // A Symmetry Check's face: its class (mitcad#3867).
    if (symmetryToolTip(help->pos(), help->globalPos())) {
      return true;
    }
  }
  const bool handled = QOpenGLWidget::event(event);
  if (event->type() == QEvent::DevicePixelRatioChange) {
    applyDevicePixelRatio();
  } else if (event->type() == QEvent::ApplicationPaletteChange || event->type() == QEvent::PaletteChange) {
    // The theme reaches a child widget as its own palette's change, the
    // application's change comes on its own (mitcad#2145): either one.
    emit themeChanged();
  } else if (event->type() == QEvent::Show && m_glAttached) {
    // Shown again in a window not exposed yet (a move to a new window):
    // where Qt never exposes it (Windows session 0) the view would draw
    // nothing until something else asked for a frame, so the move's attach
    // (mitcad#2125) would wait for it too.
    requestFrame();
  }
  return handled;
}

bool OcctViewer::ignoresClickWithoutGraphics(const QMouseEvent* event, const char* what) const {
  // A view whose graphics never attached (mitcad#2125) has no window:
  // OCCT's picking (MoveTo) reads the null window and crashes
  // (mitcad#2295). A click there does nothing; the hover and the
  // orientation cube already return early without a window.
  if (!m_view.IsNull() && !m_view->Window().IsNull()) {
    return false;
  }
  const char* button = event->button() == Qt::LeftButton    ? "left"
                       : event->button() == Qt::RightButton ? "right"
                                                            : "other";
  qDebug().noquote() << QStringLiteral("3D view: no graphics, the %1 %2 is ignored")
                            .arg(QLatin1String(button), QLatin1String(what));
  return true;
}

void OcctViewer::mousePressEvent(QMouseEvent* event) {
  QOpenGLWidget::mousePressEvent(event);
  // A press ends a pointer move gesture where it got to (mitcad#2784): the
  // press is a click or a drag of its own, Shift + click a pick.
  endPointerMove();
  if (ignoresClickWithoutGraphics(event, "press")) {
    return;
  }
  // A window selection released just before, which no frame has applied yet
  // (a large design's frame takes long): before anything of this press.
  if (event->button() == Qt::LeftButton) {
    applyPendingWindow();
  }
  // The left and the right button together (mitcad#3864): the second of
  // them starts their drag while the first has not begun its own; a press
  // during the gesture is the gesture's.
  if (m_leftRightBound) {
    if (m_leftRight.starts(event->button(), event->buttons(), leftRightAllowed(event->position()))) {
      startLeftRightChord(event);
      return;
    }
    if (m_leftRight.press(event->button(), event->buttons(), event->position())) {
      return;
    }
  }
  // A press that navigates (an orbit, a pan, a zoom, the orientation cube)
  // takes the view over from View › Turntable before the drag begins at
  // its camera (mitcad#3249); a click that picks leaves it turning.
  if (m_turntable && navigationPress(event->position().toPoint(), event->button(), event->modifiers())) {
    stopTurntable(QStringLiteral("a press that navigates"));
  }
  m_pointerModifiers = event->modifiers();
  disarmPickList(); // another button too: a held left press lists nothing
  if (event->buttons() == event->button()) {
    resetOrbitWrap(); // the first button: a new drag
    // An orbit it starts may roll near the edge, not the cube's (mitcad#5006).
    m_edgeRollSource = !(event->button() == Qt::LeftButton && isOnOrientationCube(event->position()));
    // The cube's drag keeps OCCT's orbit, whatever the orbit style (mitcad#5956).
    m_cubeOrbitSource = !m_edgeRollSource;
  }
  // The keys of the first button's press decide the whole press, also for
  // a button pressed while it is held (mitcad#1571): OCCT looks up the
  // gesture again whenever the keys it is given change, and with a button
  // down it then stops taking the press as a click.
  if (event->buttons() == event->button() || !m_buttonKeys) {
    m_buttonKeys = event->modifiers();
  }
  const Qt::KeyboardModifiers keys = *m_buttonKeys;
  // A middle-button double-click's second press is held back from the
  // navigation (mitcad#2663): its release shows the home view; another
  // button pressed with it gives the view the held press first.
  const MiddleHomeClick::Step middleHome =
      m_middleHome.press(event->type() == QEvent::MouseButtonDblClick, event->button(), event->buttons(), keys,
                         event->position());
  if (middleHome == MiddleHomeClick::Step::Drag) {
    passHeldMiddlePress(keys);
  }
  // The second press of a double-click whose first click was OK
  // (mitcad#4136): no click of its own, also when the OK cut off the view's
  // input and so the double-click's hold.
  const bool afterAccepted = m_middleClickAccepted && event->type() == QEvent::MouseButtonDblClick;
  // Only a double-click's held second press keeps what its first click hit
  // (mitcad#3397) and whether it was OK (mitcad#4136); any other press
  // begins anew.
  if (middleHome != MiddleHomeClick::Step::Hold) {
    m_middleClickOnModel.reset();
    m_middleClickAccepted = false;
  }
  // The middle and the right button together (mitcad#3138): a right press
  // with the middle held starts their gesture, any other press ends a tap's.
  if (m_middleRightBound) {
    m_middleRight.press(event->button(), event->buttons(), event->position());
  }
  // A middle click a named preset gives an action (mitcad#3138), or that
  // Middle click accepts may take as OK (mitcad#4136): the middle button
  // alone, without keys; any other press makes it no click.
  const auto anyKey = Qt::ShiftModifier | Qt::ControlModifier | Qt::AltModifier | Qt::MetaModifier;
  if (event->button() == Qt::MiddleButton && event->buttons() == Qt::MiddleButton && !(keys & anyKey) &&
      !afterAccepted &&
      (navigationMiddleClick(m_navigation) != MiddleClickAction::None || m_navigation.middleClickAccepts)) {
    m_middleClickAt = event->position();
  } else {
    m_middleClickAt.reset();
  }
  endScrollDrag();
  // Any button held may orbit, pan or drag: a navigation until it goes up
  // (a click without a move leaves the camera as it was).
  m_navigationState.setButtons(event->buttons() != Qt::NoButton);
  updateNavigation();
  if (event->button() == Qt::RightButton) {
    m_rightPressPosition = event->position();
  }
  // A right press may start a mouse gesture, another button interrupts one
  // (mitcad#3225); the view takes the press as before either way.
  pressMouseGesture(event, keys);
  // Shift with a click widens a selection scope (mitcad#217).
  setShiftHeld(keys.testFlag(Qt::ShiftModifier), false);
  if (event->button() == Qt::LeftButton) {
    m_windowSelecting = false;
    restoreWindowDecided(); // a window not reported yet: OCCT picks them all
    const bool onCube = isOnOrientationCube(event->position());
    m_f4Press = !onCube && m_orbitKey &&
                navigationAction(m_navigation, NavigationInput::LeftButton, keys, true) !=
                    NavigationAction::None;
    m_cubePress = onCube || m_f4Press;
    if (m_sketchInput && !m_cubePress) {
      return;
    }
    m_pressPosition = event->position();
    // Where a cube drag puts the pointer back at the release (mitcad#4234).
    m_cubeDragPress = event->globalPosition().toPoint();
    m_cubeDragScreen = QGuiApplication::screenAt(m_cubeDragPress);
    m_pressModifiers = keys;
    // (QWidget's mouseDoubleClickEvent passes the second press here.)
    m_pressDoubleClick = event->type() == QEvent::MouseButtonDblClick;
    m_windowPick = false;
    const NCollection_Vec2<int> pixel = toDevicePixels(event->position());
    {
      const PixelAccepts accepted(this); // each owner tested once (mitcad#5721)
      m_context->MoveTo(pixel.x(), pixel.y(), m_view, false);
    }
    const auto cubeOwner = occ::handle<AIS_ViewCubeOwner>::DownCast(m_context->DetectedOwner());
    m_cubeClick = !cubeOwner.IsNull();
    if (m_cubeClick) {
      const QPoint at = mapTo(window(), event->position().toPoint());
      qDebug().noquote() << QStringLiteral("Orientation cube pressed on %1 at %2,%3")
                                .arg(cubeName(cubeOwner->MainOrientation()))
                                .arg(at.x())
                                .arg(at.y());
    }
    if (m_cubePress && !m_cubeClick) {
      m_cubeClick = true; // F4: an orbit, not a pick
    }
    // Held still, the press lists what lies under it (mitcad#1703).
    if (!m_cubeClick) {
      armPickList(event->button(), event->buttons());
    }
    // A command's drag on a plane of its own (mitcad#3997: Place
    // Component's block of grid cells): the press is held for it, so that
    // no window selection starts; a release without a drag is passed on as
    // a click. Not with keys, not where the navigation takes the left
    // button, nor on a handle or a panel over the view.
    if (!m_cubePress && !m_cubeClick && !(keys & anyKey) && event->buttons() == Qt::LeftButton &&
        m_planeDrag.pressed && !isCovered(event->position()) &&
        !navigationPress(event->position().toPoint(), Qt::LeftButton, keys) && m_planeDrag.pressed(event->position())) {
      m_planeDragHeld = true;
      m_planeDragMoving = false;
      m_planeDragCancelled = false;
      return;
    }
    // A press on a component the joints move may drag it (mitcad#55), or
    // on a body that cannot be dragged say why (mitcad#150): the button is
    // not the view's then, so no window selection starts; a release
    // without a drag is passed on as a click.
    if (!m_cubePress && !m_cubeClick && keys == Qt::NoModifier && m_occurrenceDrag.accepts) {
      const occ::handle<SelectMgr_EntityOwner> owner = m_context->DetectedOwner();
      const auto item = itemFor(owner);
      const auto grabbed = pickedWorldPoint(owner);
      const OccurrenceDragStart start =
          item && grabbed ? m_occurrenceDrag.accepts(*item) : OccurrenceDragStart::Select;
      if (start != OccurrenceDragStart::Select) {
        m_dragItem = item;
        m_dragGrab = *grabbed;
        m_dragging = false;
        m_dragRefused = start == OccurrenceDragStart::Refuse;
        return;
      }
    }
  }
  if (middleHome == MiddleHomeClick::Step::Hold) {
    return;
  }
  const bool wasPending = m_pointerInputPending;
  m_pointerInputPending = true;
  if (UpdateMouseButtons(toDevicePixels(orbitPosition(event)),
                         viewButtons(event->buttons()), viewFlags(keys), false)) {
    requestFrame();
  } else {
    m_pointerInputPending = wasPending; // no new input to flush
  }
}

// Whether a press at `position` may start the left and the right button's
// drag (mitcad#3864): no key held with the first button, not on the
// orientation cube (its own drag and menu), no sketch tool taking the left
// button, and nothing else holding the pointer (the cube's or F4's orbit,
// the pick list, a component dragged, a trackpad scroll's drag, a pointer
// move gesture, a mouse gesture's drag).
bool OcctViewer::leftRightAllowed(const QPointF& position) {
  const auto anyKey = Qt::ShiftModifier | Qt::ControlModifier | Qt::AltModifier | Qt::MetaModifier;
  return !(pressKeys(m_pointerModifiers) & anyKey) && !m_sketchInput && !m_cubePress && !m_f4Press &&
         !m_pickListHeld && !m_dragging && !m_scrollDragging && !m_pointerMove && !m_gesture.dragging() &&
         !isOnOrientationCube(position);
}

// The second of the left and the right button pressed (mitcad#3864): what
// the first one began ends without its result (a click's pick, a window
// selection, a component's drag, the pick list, a mouse gesture, a right
// drag's navigation, the context menu), and the view gets both buttons with
// the gesture's own flag, bound to the row's action (bindGestures).
void OcctViewer::startLeftRightChord(const QMouseEvent* event) {
  if (m_turntable) {
    stopTurntable(QStringLiteral("a press that navigates")); // mitcad#3249
  }
  cancelPointerInteraction();
  m_leftRight.begin();
  m_edgeRollSource = true; // its orbit may roll near the edge (mitcad#5006)
  m_cubeOrbitSource = false; // and takes the orbit style (mitcad#5956)
  m_pointerModifiers = event->modifiers();
  m_buttonKeys = Qt::KeyboardModifiers(Qt::NoModifier);
  m_navigationState.setButtons(true);
  updateNavigation();
  m_pointerInputPending = true;
  UpdateMouseButtons(toDevicePixels(orbitPosition(event)), kLeftRightButtons, kLeftRightDrag, false);
  requestFrame();
  qDebug() << "Left and right drag started";
}

// A move while the navigation binds the left and the right button's drag
// (mitcad#3864): with both held, the gesture's drag; one of them found up
// (its release went elsewhere), the drag's end; a button the gesture took
// still held, nothing. False for a move that is not the gesture's.
bool OcctViewer::leftRightChordMove(const QMouseEvent* event) {
  switch (m_leftRight.move(event->position(), event->buttons())) {
  case LeftRightChord::Step::Pass:
    return false;
  case LeftRightChord::Step::Held:
    return true;
  case LeftRightChord::Step::End:
    endLeftRightChord(event, "a release went elsewhere");
    return true;
  case LeftRightChord::Step::Drag: {
    const QPointF at = orbitPosition(event);
    bool moved = UpdateMousePosition(toDevicePixels(at), kLeftRightButtons, kLeftRightDrag, false);
    // An orbit drag turns by the pointer's fractions of a pixel too.
    moved = refineOrbit(at * devicePixelRatioF()) || moved;
    if (moved) {
      requestFrame();
    }
    wrapOrbitCursor(event);
    return true;
  }
  }
  return false;
}

// The left and the right button's drag ends (mitcad#3864): the view lets
// both buttons up, which selects nothing (no selection scheme has the
// gesture's flag), and the navigation ends with the next frame.
void OcctViewer::endLeftRightChord(const QMouseEvent* event, const char* how) {
  m_pointerInputPending = true;
  UpdateMouseButtons(toDevicePixels(orbitPosition(event)), Aspect_VKeyMouse_NONE, kLeftRightDrag, false);
  requestFrame();
  if (m_navigationState.buttons()) {
    buttonsReleased();
  }
  if (event->buttons() == Qt::NoButton) {
    resetOrbitWrap();
    m_buttonKeys.reset();
  }
  qDebug().noquote() << QStringLiteral("Left and right drag ended: %1").arg(QLatin1String(how));
}

// The held second press of a middle double-click (mitcad#2663) turned out
// to be a drag: the view gets it where it was pressed, as any middle press,
// before the move or press that ended the hold.
void OcctViewer::passHeldMiddlePress(Qt::KeyboardModifiers keys) {
  m_pointerInputPending = true;
  UpdateMouseButtons(toDevicePixels(m_middleHome.heldAt()), viewButtons(Qt::MiddleButton), viewFlags(keys), false);
  requestFrame();
}

// Mouse gestures (mitcad#3225, view/MouseGestures.hpp). A right press arms
// one when the view is idle, gestures are on with a direction assigned and
// the press has the keys mouseGestureKeys gives the navigation (none where
// the scheme leaves the right drag free, Ctrl where it orbits); not on the
// orientation cube, whose right click is its menu's. Another button pressed
// meanwhile interrupts it: the camera's chords come first.
void OcctViewer::pressMouseGesture(const QMouseEvent* event, Qt::KeyboardModifiers keys) {
  const bool wasArmed = m_gesture.armed();
  // Only a right press alone with the gesture's keys asks further, so that
  // with gestures off a press does nothing it did not do before (the cube's
  // test picks under the pointer).
  std::optional<Qt::KeyboardModifiers> trigger;
  bool allowed = false;
  if (event->button() == Qt::RightButton && event->buttons() == Qt::RightButton) {
    trigger = mouseGestureKeys(m_navigation);
    const auto anyKey = Qt::ShiftModifier | Qt::ControlModifier | Qt::AltModifier | Qt::MetaModifier;
    allowed = trigger && (keys & anyKey) == *trigger && m_gestureHooks.idle && m_gestureHooks.name &&
              m_gestureHooks.available && m_gestureHooks.idle() && !isOnOrientationCube(event->position());
  }
  const bool armed = m_gesture.press(event->button(), event->buttons(), keys, trigger, allowed, event->position());
  if (wasArmed && !armed) {
    if (m_gestureGuide != nullptr) {
      m_gestureGuide->dismiss();
    }
    qDebug() << "Mouse gesture cancelled: another button";
  }
}

void OcctViewer::moveMouseGesture(const QMouseEvent* event) {
  const bool wasDragging = m_gesture.dragging();
  if (!m_gesture.move(event->position(), event->buttons())) {
    if (!m_gesture.armed()) {
      // The right button went up where the view did not see it, or another
      // came: nothing runs.
      if (m_gestureGuide != nullptr) {
        m_gestureGuide->dismiss();
      }
      if (wasDragging) {
        qDebug() << "Mouse gesture cancelled: the button was released elsewhere";
      }
    }
    return;
  }
  showMouseGestureGuide();
}

// The guide about the press: each direction's command by its name, dimmed
// when it does not run now; the one pointed at named under the pointer.
// Logs the direction pointed at when it changes ("Mouse gesture guide:
// up, Front" or "…: left, nothing").
void OcctViewer::showMouseGestureGuide() {
  if (m_gestureGuide == nullptr) {
    m_gestureGuide = new MouseGestureGuide(this);
  }
  MouseGestureGuide::Entries entries;
  for (int direction = 0; direction < kMouseGestureDirections; ++direction) {
    const QString id = m_navigation.gestures.command(direction);
    const QString name = id.isEmpty() ? QString() : m_gestureHooks.name(id);
    if (!name.isEmpty()) {
      entries[std::size_t(direction)] = {name, m_gestureHooks.available(id)};
    }
  }
  const bool shown = m_gestureGuide->isVisible();
  const std::optional<int> before = m_gestureGuide->pointed();
  const std::optional<int> pointed = m_gesture.pointed();
  m_gestureGuide->showAt(m_gesture.origin(), m_gesture.position(), entries, pointed, m_gesture.reach());
  if (!shown) {
    qDebug() << "Mouse gesture started";
  }
  if (pointed && (!shown || before != pointed)) {
    const QString text = m_gestureGuide->pointerText();
    qDebug().noquote() << QStringLiteral("Mouse gesture guide: %1, %2")
                              .arg(QLatin1String(mouseGestureDirectionId(*pointed)),
                                   text.isEmpty() ? QStringLiteral("nothing") : text);
  }
}

// The release: the command of the direction chosen, when there is one and
// it runs now, emitted once; a release nearer the press than the guide's
// inner circle, an unassigned direction or a command not available now runs
// nothing (logged). A still click is no gesture and says nothing. True when
// the release ended a gesture's drag (also one brought back to its press):
// no click's menu then.
bool OcctViewer::releaseMouseGesture(const QMouseEvent* event) {
  if (!m_gesture.armed()) {
    return false;
  }
  const bool dragged = m_gesture.dragging();
  const std::optional<int> direction = m_gesture.release(event->button(), event->buttons(), event->position());
  if (m_gestureGuide != nullptr) {
    m_gestureGuide->dismiss();
  }
  if (!direction) {
    if (dragged) {
      qDebug() << "Mouse gesture ended without a direction";
    }
    return dragged;
  }
  const char* way = mouseGestureDirectionId(*direction);
  const QString id = m_navigation.gestures.command(*direction);
  if (id.isEmpty() || !m_gestureHooks.name || m_gestureHooks.name(id).isEmpty()) {
    qDebug().noquote() << QStringLiteral("Mouse gesture %1: no command").arg(QLatin1String(way));
    return true;
  }
  if (!m_gestureHooks.available || !m_gestureHooks.available(id)) {
    qDebug().noquote() << QStringLiteral("Mouse gesture %1: %2 is not available now").arg(QLatin1String(way), id);
    return true;
  }
  qDebug().noquote() << QStringLiteral("Mouse gesture %1: %2").arg(QLatin1String(way), id);
  emit mouseGestureCommand(id);
  return true;
}

void OcctViewer::cancelMouseGesture(const char* why) {
  const bool dragged = m_gesture.dragging();
  m_gesture.cancel();
  if (m_gestureGuide != nullptr) {
    m_gestureGuide->dismiss();
  }
  if (dragged) {
    qDebug().noquote() << QStringLiteral("Mouse gesture cancelled: %1").arg(QLatin1String(why));
  }
}

// A named preset's still middle click at `position` (mitcad#3138,
// navigationMiddleClick): the fixed orbit center at the model point there
// (as Set Orbit Center Here; nothing over empty space), the view slid so
// that the point there comes to its middle (over empty space the point of
// the plane through what the view looks at), or both. The view's own
// gesture of the press has ended; the zoom and the direction stay.
void OcctViewer::middleClicked(const QPointF& position) {
  const MiddleClickAction action = navigationMiddleClick(m_navigation);
  if (action == MiddleClickAction::None || m_view.IsNull() || m_view->Window().IsNull()) {
    return;
  }
  const std::optional<gp_Pnt> onModel = modelPointAt(toDevicePixels(position));
  // Kept for a double-click this click may begin (mitcad#3397): taken here,
  // before the centering below moves the camera, so that the second click
  // does not have to pick again at a place the camera has since moved.
  m_middleClickOnModel = onModel.has_value();
  if (action != MiddleClickAction::OrbitCenter) {
    const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
    const std::optional<gp_Pnt> point = onModel ? onModel : viewPlanePoint(position, camera->Center());
    if (point) {
      // Across the view direction only: the camera slides, as a pan does.
      const gp_Vec offset(camera->Center(), *point);
      const gp_Vec direction(camera->Direction());
      const gp_Vec across = offset - direction * offset.Dot(direction);
      occ::handle<Graphic3d_Camera> end = new Graphic3d_Camera();
      end->Copy(camera);
      end->SetEyeAndCenter(camera->Eye().Translated(across), camera->Center().Translated(across));
      qDebug() << "View centered: middle click";
      runViewOperation(QStringLiteral("center"), [this, &end] { moveCamera(end); });
    }
  }
  if (action != MiddleClickAction::Center && onModel) {
    setOrbitCenter(onModel);
  }
}

std::optional<gp_Pnt> OcctViewer::pickedWorldPoint(const occ::handle<SelectMgr_EntityOwner>& owner) const {
  if (owner.IsNull()) {
    return std::nullopt;
  }
  const occ::handle<StdSelect_ViewerSelector3d>& selector = m_context->MainSelector();
  for (int rank = 1; rank <= selector->NbPicked(); ++rank) {
    if (selector->Picked(rank) == owner) {
      return pickedPointOf(rank);
    }
  }
  return std::nullopt;
}

gp_Pnt OcctViewer::pickedPointOf(int rank) const {
  const occ::handle<StdSelect_ViewerSelector3d>& selector = m_context->MainSelector();
  const gp_Pnt found = selector->PickedPoint(rank);
  if (!m_exactFacePicks) {
    return found;
  }
  // mitcad#4114: OCCT's point is the face's point nearest the eye within
  // the pick's pixel tolerance (kPickTolerance), on a sloped face pixels
  // away from the pointer; the line of sight through the pointer's pixel
  // meets the face itself here.
  const occ::handle<SelectMgr_EntityOwner>& owner = selector->Picked(rank);
  const occ::handle<StdSelect_BRepOwner> brep = occ::handle<StdSelect_BRepOwner>::DownCast(owner);
  if (brep.IsNull() || !brep->HasShape() || brep->Shape().ShapeType() != TopAbs_FACE) {
    return found;
  }
  const SelectMgr_SelectingVolumeManager& volume = selector->GetManager();
  if (volume.GetActiveSelectionType() != SelectMgr_SelectionType_Point) {
    return found;
  }
  // The line of sight through the pick's pixel, as toWidgetF maps the
  // view: the frustum's own near and far points lie a pixel lower (OCCT's
  // SelectMgr_FrustumBuilder maps the pixel's y as height - 1 - y).
  int viewWidth = 0;
  int viewHeight = 0;
  if (m_view->Window().IsNull()) {
    return found;
  }
  m_view->Window()->Size(viewWidth, viewHeight);
  if (viewWidth <= 0 || viewHeight <= 0) {
    return found;
  }
  const gp_Pnt2d mouse = volume.GetMousePosition();
  if (!std::isfinite(mouse.X()) || !std::isfinite(mouse.Y())) {
    return found;
  }
  const double ndcX = 2.0 * mouse.X() / viewWidth - 1.0;
  const double ndcY = 1.0 - 2.0 * mouse.Y() / viewHeight;
  const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
  gp_Pnt eye = camera->UnProject(gp_Pnt(ndcX, ndcY, -1.0));
  gp_Pnt away = camera->UnProject(gp_Pnt(ndcX, ndcY, 1.0));
  // In the object's own coordinates, where its face is (an occurrence's
  // placement, the explode view's offset).
  gp_Trsf placement;
  if (owner->HasSelectable() && owner->Selectable()->HasTransformation()) {
    placement = owner->Selectable()->Transformation();
  }
  const gp_Trsf inverse = placement.Inverted();
  eye.Transform(inverse);
  away.Transform(inverse);
  const double reach = eye.Distance(away);
  if (!(reach > Precision::Confusion())) {
    return found;
  }
  IntCurvesFace_ShapeIntersector intersector;
  intersector.Load(brep->Shape(), Precision::Confusion());
  intersector.PerformNearest(gp_Lin(eye, gp_Dir(gp_Vec(eye, away))), 0.0, reach);
  if (!intersector.IsDone() || intersector.NbPnt() < 1) {
    // The pointer beside the face, within the pick's tolerance: OCCT's
    // point, the face's nearest.
    return found;
  }
  gp_Pnt hit = intersector.Pnt(1);
  hit.Transform(placement);
  return hit;
}

std::optional<gp_Pnt> OcctViewer::viewPlanePoint(const QPointF& position, const gp_Pnt& through) const {
  const NCollection_Vec2<int> pixel = toDevicePixels(position);
  double x = 0, y = 0, z = 0, dx = 0, dy = 0, dz = 0;
  m_view->ConvertWithProj(pixel.x(), pixel.y(), x, y, z, dx, dy, dz);
  const gp_XYZ from(x, y, z);
  const gp_XYZ direction(dx, dy, dz);
  const gp_XYZ normal = m_view->Camera()->Direction().XYZ();
  const double along = direction.Dot(normal);
  if (std::abs(along) < 1e-12) {
    return std::nullopt;
  }
  return gp_Pnt(from + direction * ((through.XYZ() - from).Dot(normal) / along));
}

std::optional<gp_Pnt> OcctViewer::planePoint(const QPointF& position, const gp_Ax3& plane) const {
  const NCollection_Vec2<int> pixel = toDevicePixels(position);
  double x = 0, y = 0, z = 0, dx = 0, dy = 0, dz = 0;
  m_view->ConvertWithProj(pixel.x(), pixel.y(), x, y, z, dx, dy, dz);
  const gp_XYZ from(x, y, z);
  const gp_XYZ direction(dx, dy, dz);
  const gp_XYZ normal = plane.Direction().XYZ();
  const double along = direction.Dot(normal);
  if (std::abs(along) < 1e-9) {
    return std::nullopt; // looking along the plane
  }
  const double reach = (plane.Location().XYZ() - from).Dot(normal) / along;
  if (reach < 0.0) {
    return std::nullopt; // the plane is behind the eye there
  }
  return gp_Pnt(from + direction * reach);
}

std::optional<std::pair<gp_Pnt, gp_Dir>> OcctViewer::pointerRay(const QPointF& position) const {
  if (m_view.IsNull() || m_view->Window().IsNull()) {
    return std::nullopt;
  }
  const NCollection_Vec2<int> pixel = toDevicePixels(position);
  double x = 0, y = 0, z = 0, dx = 0, dy = 0, dz = 0;
  m_view->ConvertWithProj(pixel.x(), pixel.y(), x, y, z, dx, dy, dz);
  const gp_Vec direction(dx, dy, dz);
  if (direction.Magnitude() < 1e-12) {
    return std::nullopt;
  }
  return std::make_pair(gp_Pnt(x, y, z), gp_Dir(direction));
}

void OcctViewer::setPlaneDrag(const QObject* owner, PlaneDrag drag) {
  if (m_planeDragHeld) {
    // Another owner's press: the rest of it is nobody's.
    m_planeDragCancelled = true;
    m_planeDragMoving = false;
  }
  m_planeDragOwner = owner;
  m_planeDrag = std::move(drag);
}

void OcctViewer::clearPlaneDrag(const QObject* owner) {
  if (owner == nullptr || owner != m_planeDragOwner) {
    return;
  }
  if (m_planeDragHeld) {
    m_planeDragCancelled = true; // its release swallowed, nothing told
    m_planeDragMoving = false;
  }
  m_planeDragOwner = nullptr;
  m_planeDrag = PlaneDrag();
}

// The press a command's drag on its plane held ends (mitcad#3997): the
// pointer cut off; the owner is told unless Escape told it already.
void OcctViewer::endPlaneDrag(bool tellOwner) {
  const bool tell = tellOwner && m_planeDragHeld && !m_planeDragCancelled;
  m_planeDragHeld = false;
  m_planeDragMoving = false;
  m_planeDragCancelled = false;
  if (tell && m_planeDrag.cancelled) {
    m_planeDrag.cancelled();
  }
}

// Escape during a command's drag on its plane (mitcad#3997): nothing is
// chosen, and the rest of the press (its moves, its release) does nothing.
void OcctViewer::cancelPlaneDrag(const char* how) {
  if (!m_planeDragHeld || m_planeDragCancelled) {
    return;
  }
  m_planeDragCancelled = true;
  m_planeDragMoving = false;
  qDebug().noquote() << QStringLiteral("Plane drag cancelled: %1").arg(QLatin1String(how));
  if (m_planeDrag.cancelled) {
    m_planeDrag.cancelled();
  }
}

bool OcctViewer::cancelOccurrenceDrag() {
  if (!m_dragItem || !m_dragging || m_dragRefused) {
    return false;
  }
  // Held as a refused press until its release: neither a drag nor a window
  // selection.
  m_dragRefused = true;
  qDebug().noquote() << QStringLiteral("Component drag cancelled: Escape");
  if (m_occurrenceDrag.finished) {
    m_occurrenceDrag.finished(OccurrencePointer{m_dragGrab, std::nullopt, QPointF()}, true);
  }
  return true;
}

std::optional<OccurrencePointer> OcctViewer::occurrencePointer(const QPointF& position) const {
  if (toDevicePixels(position) == toDevicePixels(m_pressPosition)) {
    return OccurrencePointer{m_dragGrab, std::nullopt, position};
  }
  const auto target = viewPlanePoint(position, m_dragGrab);
  if (!target) {
    return std::nullopt;
  }
  // The pointer's ray too (mitcad#4053): a joint drag keeps the grabbed
  // point on it where the joints let it.
  return OccurrencePointer{*target, pointerRay(position), position};
}

void OcctViewer::endOccurrenceDrag(const QPointF& position, bool cancelled) {
  const bool dragging = m_dragging && !m_dragRefused;
  m_dragItem.reset();
  m_dragging = false;
  m_dragRefused = false;
  if (!dragging || !m_occurrenceDrag.finished) {
    return;
  }
  const auto pointer = cancelled ? std::nullopt : occurrencePointer(position);
  m_occurrenceDrag.finished(pointer.value_or(OccurrencePointer{m_dragGrab, std::nullopt, position}), !pointer);
}

void OcctViewer::mouseReleaseEvent(QMouseEvent* event) {
  QOpenGLWidget::mouseReleaseEvent(event);
  if (ignoresClickWithoutGraphics(event, "release")) {
    return;
  }
  m_pointerModifiers = event->modifiers();
  // The left and the right button's drag (mitcad#3864) ends as either goes
  // up; the button still held, or another pressed during it, goes up
  // without a click, a window or a menu.
  if (m_leftRightBound) {
    switch (m_leftRight.release(event->button(), event->buttons())) {
    case LeftRightChord::Step::End:
      endLeftRightChord(event, "a button was released");
      return;
    case LeftRightChord::Step::Held:
      if (event->buttons() == Qt::NoButton) {
        resetOrbitWrap();
        m_buttonKeys.reset();
      }
      return;
    case LeftRightChord::Step::Pass:
    case LeftRightChord::Step::Drag:
      break;
    }
  }
  disarmPickList();
  if (m_pickListHeld && event->button() == Qt::LeftButton) {
    // The press that opened the pick list (mitcad#1703): its release is the
    // list's, no click and no window (nor a command's drag on its plane).
    m_pickListHeld = false;
    endPlaneDrag(true);
    if (event->buttons() == Qt::NoButton) {
      resetOrbitWrap();
      m_buttonKeys.reset();
    }
    return;
  }
  // Where the view has the release: after an orbit past the edge of the
  // screen, as far from the press as the whole drag went.
  const QPointF released = orbitPosition(event);
  // A cube drag's hidden pointer comes back where the press was on the cube
  // (mitcad#4234); the view still has the release where the drag went.
  if (event->button() == Qt::LeftButton && m_cubeDragHidden) {
    showCubeDragPointer(true);
  }
  // The release belongs to the press: its keys, not the ones held now
  // (mitcad#1571); the live keys count again once every button is up.
  const Qt::KeyboardModifiers keys = pressKeys(event->modifiers());
  if (event->buttons() == Qt::NoButton) {
    resetOrbitWrap();
    m_buttonKeys.reset();
  }
  if (event->buttons() == Qt::NoButton && m_navigationState.buttons()) {
    buttonsReleased();
  }
  // A middle-button double-click released where it was pressed shows the
  // home view, as Home does (mitcad#2663); the view never had its second
  // press, so its navigation and the selection stay as they were.
  switch (m_middleHome.release(event->button(), event->buttons(), event->position())) {
  case MiddleHomeClick::Step::Home: {
    m_middleClickAt.reset();
    const std::optional<bool> firstClickOnModel = m_middleClickOnModel;
    m_middleClickOnModel.reset();
    // Its first click was OK (mitcad#4136): nothing more.
    if (m_middleClickAccepted) {
      m_middleClickAccepted = false;
      qDebug() << "Middle double-click: its first click was OK, no home view";
      return;
    }
    // The F preset fits everything instead (mitcad#3138).
    if (navigationMiddleDoubleClickFits(m_navigation)) {
      qDebug() << "View fit: middle-button double-click";
      fitAll();
      return;
    }
    // The CA preset fits everything when the first click was on empty
    // space (mitcad#3397), at the orientation the view has: the first
    // click's centering only slid the camera, and fitAll ends its glide.
    if (navigationMiddleDoubleClickFitsOnEmpty(m_navigation) && firstClickOnModel.has_value() &&
        !*firstClickOnModel) {
      qDebug() << "View fit: middle-button double-click in empty space";
      fitAll();
      return;
    }
    qDebug() << "View home: middle-button double-click";
    runViewOperation(QStringLiteral("home"), [this] { goHome(); });
    return;
  }
  case MiddleHomeClick::Step::Drag:
    passHeldMiddlePress(keys); // moved without a move event: a drag after all
    break;
  case MiddleHomeClick::Step::Pass:
  case MiddleHomeClick::Step::Hold:
    break;
  }
  // A right button pressed while the middle one was held is part of their
  // gesture (mitcad#3138): its release opens no menu, and a still tap gives
  // the middle drag that follows its own action (viewFlags).
  const bool chordRight = m_middleRightBound &&
                          m_middleRight.release(event->button(), event->buttons(), event->position());
  const bool rightClick = event->button() == Qt::RightButton && !chordRight &&
                          (PressedMouseButtons() & Aspect_VKeyMouse_RightButton) != 0;
  const bool cube = m_cubePress && event->button() == Qt::LeftButton;
  if (m_sketchInput && event->button() == Qt::LeftButton && !cube) {
    return;
  }
  if (m_planeDragHeld && event->button() == Qt::LeftButton) {
    // A command's drag on its plane (mitcad#3997): let go, its end; after
    // Escape, nothing; without a drag, the click it was.
    const bool moving = m_planeDragMoving;
    const bool cancelled = m_planeDragCancelled;
    m_planeDragHeld = false;
    m_planeDragMoving = false;
    m_planeDragCancelled = false;
    if (cancelled) {
      return;
    }
    if (moving) {
      if (m_planeDrag.finished) {
        m_planeDrag.finished(event->position());
      }
      return;
    }
    if (m_planeDrag.cancelled) {
      m_planeDrag.cancelled();
    }
    m_windowPick = false;
    ResetPreviousMoveTo();
    m_clickPosition = m_pressPosition;
    m_clickDoubleClick = m_pressDoubleClick;
    const Aspect_VKeyFlags pressFlags = viewFlags(m_pressModifiers);
    m_pointerInputPending = true;
    UpdateMouseButtons(toDevicePixels(m_pressPosition), Aspect_VKeyMouse_LeftButton, pressFlags, false);
    UpdateMouseButtons(toDevicePixels(m_pressPosition), Aspect_VKeyMouse_NONE, pressFlags, false);
    requestFrame();
    return;
  }
  if (m_dragItem && event->button() == Qt::LeftButton) {
    if (m_dragging) {
      endOccurrenceDrag(event->position(), false);
      return;
    }
    // No drag: the press and its release reach the view as a click.
    m_dragItem.reset();
    m_dragRefused = false;
    m_windowPick = false;
    ResetPreviousMoveTo();
    m_clickPosition = m_pressPosition;
    m_clickDoubleClick = m_pressDoubleClick;
    const Aspect_VKeyFlags flags = viewFlags(m_pressModifiers);
    m_pointerInputPending = true;
    UpdateMouseButtons(toDevicePixels(m_pressPosition), Aspect_VKeyMouse_LeftButton, flags, false);
    UpdateMouseButtons(toDevicePixels(m_pressPosition), Aspect_VKeyMouse_NONE, flags, false);
    requestFrame();
    return;
  }
  if (event->button() == Qt::LeftButton) {
    // How far it went: an orbit past the edge can end where it began.
    const QPointF moved = released - m_pressPosition;
    m_windowPick = std::hypot(moved.x(), moved.y()) > kDragPixels;
    if (m_windowPick) {
      m_cubeClick = false;
      // Dragged to the left, a window also takes what it crosses.
      m_context->MainSelector()->AllowOverlapDetection(moved.x() < 0 && !cube);
      // The window's rectangle decides which part of a body edge it took
      // (mitcad#217) until the selection is reported.
      m_windowRect = QRectF(m_pressPosition, event->position()).normalized();
      m_windowCrossing = moved.x() < 0;
      m_windowSelecting = !cube;
      if (timingLogged()) {
        m_windowClock.start();
        m_windowShowPending = false;
      }
      // Whole bodies by their boxes where they decide (mitcad#1275), before
      // OCCT's pick on the next frame.
      decideWindowByBounds();
    } else {
      setShiftHeld(keys.testFlag(Qt::ShiftModifier), false);
      // Picking aids or a scene update can clear the detected owner
      // without changing the last hover pixel. Resolve the click again.
      ResetPreviousMoveTo();
      m_clickPosition = event->position();
      m_clickDoubleClick = m_pressDoubleClick;
    }
  }
  const Aspect_VKeyFlags flags = viewFlags(keys);
  if (cube) {
    m_cubePress = false;
    m_f4Press = false;
  }
  const bool wasPending = m_pointerInputPending;
  m_pointerInputPending = true;
  if (UpdateMouseButtons(toDevicePixels(released), viewButtons(event->buttons()), flags, false)) {
    requestFrame();
  } else {
    m_pointerInputPending = wasPending;
  }
  // A still middle click with a named preset's action (mitcad#3138), once
  // the view's own gesture of the press has ended. With Middle click
  // accepts (mitcad#4136) it is the window's OK first, while a command
  // panel is open or a sketch tool draws; the window runs it once the
  // view's input has ended (connected queued).
  if (event->button() == Qt::MiddleButton && m_middleClickAt) {
    const QPointF pressed = *m_middleClickAt;
    m_middleClickAt.reset();
    const QPointF moved = event->position() - pressed;
    if (event->buttons() == Qt::NoButton && std::hypot(moved.x(), moved.y()) <= kDragPixels) {
      if (middleClickIsOk()) {
        m_middleClickAccepted = true;
        emit middleClickAccepted();
      } else {
        middleClicked(pressed);
      }
    }
  }
  // A mouse gesture's release runs its direction's command (mitcad#3225):
  // a drag, so no click's menu below, also when it came back to its press.
  const bool gestureDragged = releaseMouseGesture(event);
  // Release the view's gesture before a context menu can take input,
  // including when a caller connects directly to these signals.
  if (rightClick && !gestureDragged) {
    const QPointF moved = released - m_rightPressPosition;
    if (std::hypot(moved.x(), moved.y()) <= kDragPixels) {
      if (isOnOrientationCube(event->position())) {
        m_context->ClearDetected(false);
        emit orientationCubeMenuRequested(event->globalPosition().toPoint());
      } else {
        // The context menu is for what a Shift+click would take in a
        // selection scope (mitcad#217): a face in sketch mode offers Project.
        const bool widen = m_scoped && !m_shiftHeld && m_expandedFilter != m_filter;
        m_contextPick = true;
        if (widen) {
          activateAllPicking();
        }
        const NCollection_Vec2<int> pixel = toDevicePixels(event->position());
        {
          const PixelAccepts accepted(this); // each owner tested once (mitcad#5721)
          m_context->MoveTo(pixel.x(), pixel.y(), m_view, false);
        }
        // The model point there, for Set Orbit Center Here (mitcad#1791).
        m_contextPoint = pickedModelPoint();
        m_contextPointGlobal = event->globalPosition().toPoint();
        const occ::handle<SelectMgr_EntityOwner> detected = m_context->DetectedOwner();
        const auto item = itemFor(detected);
        SelectionItem target = item && accepts(detected) ? *item : SelectionItem();
        // Where the right click hit it, as a left click's pick carries it
        // (OnSelectionChanged): in its component's coordinates, of the
        // detected owner's own entity (mitcad#3410: a Note started from the
        // menu points its arrow there).
        if (target.isValid()) {
          target.at = pickedPoint(detected);
        }
        m_contextPick = false;
        if (widen) {
          m_context->ClearDetected(false);
          activateAllPicking();
        }
        emit contextMenuRequested(event->globalPosition().toPoint(), target);
      }
    }
  }
}

void OcctViewer::mouseMoveEvent(QMouseEvent* event) {
  QOpenGLWidget::mouseMoveEvent(event);
  m_pointerModifiers = event->modifiers();
  m_pointerOutside = false; // in the view again (mitcad#5160)
  // The pick list (mitcad#1703): a press that moves is a drag, not a hold;
  // the moves of the press that opened the list are the list's.
  if (m_pickListHeld) {
    if (event->buttons() != Qt::NoButton) {
      return;
    }
    m_pickListHeld = false; // a release this widget did not get
  }
  if (m_pickListArmed) {
    const QPointF moved = event->position() - m_pickListPosition;
    if (event->buttons() == Qt::NoButton || std::hypot(moved.x(), moved.y()) > kDragPixels) {
      disarmPickList();
    }
  }
  m_hoverMoved = true; // the next frame says where the mouse is on the item
  if (m_scrollDragging) {
    endScrollDrag();
  }
  if (event->buttons() == Qt::NoButton) {
    // The hover with Shift shows what a widened click picks (mitcad#217).
    setShiftHeld(event->modifiers().testFlag(Qt::ShiftModifier), false);
  }
  // The move an orbit's cursor jump itself caused (view/OrbitWrap.hpp):
  // macOS posts the cursor's new place as a move without buttons, which the
  // guard below would take for a lost release, ending the orbit. It brings
  // the view nothing new (the wrap puts it where the view already is).
  if (event->buttons() == Qt::NoButton && m_orbitWrap.takeJumpMove(event->globalPosition())) {
    orbitPosition(event);
    return;
  }
  // The left and the right button's drag (mitcad#3864), and the moves of a
  // button it took that is still held.
  if (m_leftRightBound && leftRightChordMove(event)) {
    return;
  }
  // Keys held with every button up may pan, orbit or zoom (mitcad#2784).
  if (pointerMoveNavigation(event)) {
    return;
  }
  // AppKit menu tracking and other controls may receive a release that
  // never reaches this widget. OCCT does not reconcile buttons on motion;
  // discard the old gesture before hover motion can continue its orbit.
  if (event->buttons() == Qt::NoButton &&
      (PressedMouseButtons() != Aspect_VKeyMouse_NONE || m_cubePress || m_dragItem || m_planeDragHeld)) {
    cancelPointerInteraction();
  }
  if (event->buttons() == Qt::NoButton && m_navigationState.buttons()) {
    buttonsReleased(); // a release this widget did not get
  }
  if (event->buttons() == Qt::NoButton) {
    m_buttonKeys.reset(); // no press any more: the keys held now count
  }
  // A mouse gesture's drag shows its guide (mitcad#3225); the view gets
  // the move as before.
  if (m_gesture.armed()) {
    moveMouseGesture(event);
  }
  if (m_planeDragHeld) {
    // A command's drag on its plane (mitcad#3997): the owner draws it; the
    // view neither picks nor draws a rubber band. After Escape the rest of
    // the press does nothing.
    const QPointF moved = event->position() - m_pressPosition;
    if (!m_planeDragCancelled && !m_planeDragMoving && std::hypot(moved.x(), moved.y()) > kDragPixels) {
      m_planeDragMoving = true;
    }
    if (m_planeDragMoving && m_planeDrag.moved) {
      m_planeDrag.moved(event->position());
    }
    return;
  }
  if (m_dragItem) {
    // A component dragged (mitcad#55): the owner moves it, the view only
    // follows; a refused one stays, and the owner says why (mitcad#150).
    const QPointF moved = event->position() - m_pressPosition;
    if (!m_dragging && std::hypot(moved.x(), moved.y()) > kDragPixels) {
      m_dragging = true;
      if (m_dragRefused) {
        if (m_occurrenceDrag.refused) {
          m_occurrenceDrag.refused(*m_dragItem);
        }
      } else if (m_occurrenceDrag.started) {
        m_occurrenceDrag.started(*m_dragItem, m_dragGrab);
      }
    }
    if (m_dragging && !m_dragRefused && m_occurrenceDrag.moved) {
      if (const auto pointer = occurrencePointer(event->position())) {
        m_occurrenceDrag.moved(*pointer);
      }
    }
    return;
  }
  // Where the mouse is, for a preview on a chosen plane (mitcad#1196).
  if (event->buttons() == Qt::NoButton) {
    if (isCovered(event->position())) {
      emit pointerLeft();
    } else {
      emit pointerMoved(event->position());
    }
  }
  // While a button is held, the press's keys (mitcad#1571): OCCT would take
  // other keys for a new gesture of the held button (Option pressed during
  // a select turning it into an orbit, released during an orbit turning it
  // into a window selection) and stop taking the press as a click.
  // A middle double-click's held press (mitcad#2663): the view gets nothing
  // while it stays within the drag distance, and the press itself once it
  // moves farther, so that the drag pans or orbits from where it began.
  switch (m_middleHome.move(event->position(), event->buttons())) {
  case MiddleHomeClick::Step::Hold:
    return;
  case MiddleHomeClick::Step::Drag:
    passHeldMiddlePress(pressKeys(event->modifiers()));
    break;
  case MiddleHomeClick::Step::Pass:
  case MiddleHomeClick::Step::Home:
    break;
  }
  if (m_middleRightBound) {
    m_middleRight.move(event->position(), event->buttons()); // a right tap that moved is a drag (mitcad#3138)
  }
  if (m_middleClickAt) {
    const QPointF moved = event->position() - *m_middleClickAt;
    if (std::hypot(moved.x(), moved.y()) > kDragPixels) {
      m_middleClickAt.reset(); // a drag, not a preset's middle click (mitcad#3138)
    }
  }
  const QPointF at = orbitPosition(event);
  bool moved = UpdateMousePosition(toDevicePixels(at), viewButtons(event->buttons()),
                                   viewFlags(pressKeys(event->modifiers())), false);
  // An orbit drag turns by the pointer's fractions of a pixel too.
  moved = refineOrbit(at * devicePixelRatioF()) || moved;
  if (moved) {
    requestFrame();
  }
  wrapOrbitCursor(event);
  hideCubeDragPointer(event, at);
}

// At the edge of the screen the cursor would stop and the orbit with it: the
// cursor jumps to the opposite edge of the screen the drag is on, which the
// view does not see (view/OrbitWrap.hpp, GitHub mitcad/Mitcad#139). Touch and
// pens have no cursor of their own to move. Where the system does not move
// the cursor (Wayland), the drag tries no more and the orbit stops at the
// edge as before. With two screens side by side the shared edge jumps too:
// the cursor stays on the screen the orbit is on (mitcad#2188).
void OcctViewer::wrapOrbitCursor(const QMouseEvent* event) {
  if (myMouseActiveGesture != AIS_MouseGesture_RotateOrbit || event->source() != Qt::MouseEventNotSynthesized ||
      !m_orbitWrap.canJump()) {
    return;
  }
  const QPointF from = event->globalPosition();
  if (!m_orbitScreen) {
    m_orbitScreen = QGuiApplication::screenAt(from.toPoint());
    if (!m_orbitScreen) {
      return;
    }
    const QRect area = m_orbitScreen->geometry();
    qDebug().noquote() << QStringLiteral("Orbit on screen %1,%2 %3 x %4 of %5")
                              .arg(area.x())
                              .arg(area.y())
                              .arg(area.width())
                              .arg(area.height())
                              .arg(QGuiApplication::screens().size());
  }
  const std::optional<QPoint> to = OrbitWrap::target(from, m_orbitScreen->geometry());
  if (!to) {
    return;
  }
  QCursor::setPos(m_orbitScreen, *to);
  if (!OrbitWrap::landed(QCursor::pos(m_orbitScreen), from, *to)) {
    m_orbitWrap.refused();
    return;
  }
  // How far the jump moved the cursor in the widget's coordinates, which the
  // view gets: the event's own position, not its global one, since a drag
  // that passed onto the next screen has its global position in that
  // screen's scale and origin (mitcad#2188).
  const QPointF shift = event->position() - mapFromGlobal(QPointF(*to));
  m_orbitWrap.jumped(from, *to, shift, event->timestamp());
  qDebug().noquote() << QStringLiteral("Orbit cursor jumped to %1,%2 from %3,%4")
                            .arg(to->x())
                            .arg(to->y())
                            .arg(qRound(from.x()))
                            .arg(qRound(from.y()));
}

void OcctViewer::resetOrbitWrap() {
  showCubeDragPointer(false); // a drag cut off: shown where it is
  m_orbitWrap.reset();
  m_orbitScreen = nullptr;
}

// A drag that began on the orientation cube hides the pointer (mitcad#4234,
// GitHub mitcad/Mitcad#1434): the cube turns as a hand turning it would, the
// orbit goes on past the edges of the screen unseen (the jumps of
// wrapOrbitCursor), and the release puts the pointer back where the press
// was on the cube, so a small turn one way and back does not leave it at
// the other edge of the screen. Hidden once the drag goes further than a
// click. Not where the system does not move the cursor (Wayland: the
// pointer stays visible and the orbit stops at the edge), and shown again
// when the system refuses a jump or puts one back (XWayland, an absolute
// pointer), where it stays then. Not for F4 + left drag, the other orbit
// bindings, touch or pens: they keep the visible pointer.
void OcctViewer::hideCubeDragPointer(const QMouseEvent* event, const QPointF& at) {
  if (m_cubeDragHidden) {
    if (m_orbitWrap.stopped()) {
      qDebug().noquote() << QStringLiteral("Orbit pointer shown: the system does not move it");
      showCubeDragPointer(false);
    }
    return;
  }
  if (!m_cubePress || m_f4Press || myMouseActiveGesture != AIS_MouseGesture_RotateOrbit ||
      event->source() != Qt::MouseEventNotSynthesized || !(event->buttons() & Qt::LeftButton) ||
      m_orbitWrap.stopped() || QGuiApplication::platformName().startsWith(QLatin1String("wayland"))) {
    return;
  }
  const QPointF moved = at - m_pressPosition;
  if (std::hypot(moved.x(), moved.y()) <= kDragPixels) {
    return;
  }
  QGuiApplication::setOverrideCursor(QCursor(Qt::BlankCursor));
  m_cubeDragHidden = true;
  qDebug().noquote() << QStringLiteral("Orbit pointer hidden: a drag on the orientation cube");
}

// The pointer a cube drag hid shown again: at the release put back where the
// press was on the cube (`putBack`), otherwise where it is.
void OcctViewer::showCubeDragPointer(bool putBack) {
  if (!m_cubeDragHidden) {
    return;
  }
  m_cubeDragHidden = false;
  if (putBack) {
    if (m_cubeDragScreen) {
      QCursor::setPos(m_cubeDragScreen, m_cubeDragPress);
    } else {
      QCursor::setPos(m_cubeDragPress);
    }
    qDebug().noquote() << QStringLiteral("Orbit pointer back on the orientation cube at %1,%2")
                              .arg(m_cubeDragPress.x())
                              .arg(m_cubeDragPress.y());
  }
  QGuiApplication::restoreOverrideCursor();
  updateCubeMoveCursor(); // a hand it held back meanwhile
}

// The position the view gets for a mouse event during an orbit past the edge
// of the screen (view/OrbitWrap.hpp): the event's timestamp tells moves
// queued before a jump from later ones; a later one from the old edge is the
// cursor put back (GitHub mitcad/Mitcad#546) only when the cursor itself is
// back at that edge. While a jump is to arrive the cursor is asked before
// the wrap decides (mitcad#4234, GitHub mitcad/Mitcad#1434): on Windows a
// move made before the jump may arrive after it with a later stamp, while
// the cursor already is on the far side; it only waited in the queue. Not
// asked on other moves, so an orbit makes no call to the system on every
// move. A jump put back is undone and logged with the move and where the
// cursor is.
QPointF OcctViewer::orbitPosition(const QMouseEvent* event) {
  std::optional<QPointF> asked;
  if (m_orbitWrap.pending()) {
    asked = QPointF(m_orbitScreen ? QCursor::pos(m_orbitScreen) : QCursor::pos());
  }
  const QPointF at = m_orbitWrap.position(event->position(), event->globalPosition(), event->timestamp(), asked);
  if (m_orbitWrap.takeUndone()) {
    const QPoint cursor =
        asked ? asked->toPoint() : (m_orbitScreen ? QCursor::pos(m_orbitScreen) : QCursor::pos());
    const QPoint move = event->globalPosition().toPoint();
    qDebug().noquote() << QStringLiteral("Orbit cursor jump not taken: the system put the cursor back at the edge "
                                         "(move at %1,%2, cursor at %3,%4)")
                              .arg(move.x())
                              .arg(move.y())
                              .arg(cursor.x())
                              .arg(cursor.y());
  }
  return at;
}

void OcctViewer::wheelEvent(QWheelEvent* event) {
#ifdef Q_OS_MACOS
  // Do not feed translated scroll steps from this trackpad motion into a
  // second drag. An ordinary mouse wheel stays independent.
  if (m_macThreeFingerTracker.sliding() && m_threeFingerSlide && isTrackpadScroll(event)) {
    event->accept();
    return;
  }
#endif
  // That the wheel reached the view, not a card over it (mitcad#2414: the
  // wheel between the Browser's rows scrolls them), once per burst of
  // events.
  if (!m_wheelLogClock.isValid() || m_wheelLogClock.elapsed() > 500) {
    m_wheelLogClock.start();
    const QPoint at = event->position().toPoint();
    qDebug().noquote() << QStringLiteral("View wheel at %1,%2").arg(at.x()).arg(at.y());
  }
  // A wheel during a 3D mouse motion, or just after it, is taken for the
  // driver's emulated input (its profile's Tilt sends wheel steps by
  // default) and ignored: zooming about the cursor, it pulled a zoom in
  // back smaller (mitcad#1981, SpaceMouseWheelGuard.hpp). A wheel without a
  // recent motion zooms. The wheel's message names no device, so the
  // driver's emulator cannot be told from a real mouse here.
  const std::int64_t now = spaceMouseNow();
  if (!m_spaceMouseWheel.allowWheel(now)) {
    event->accept();
    int skipped = 0;
    if (m_spaceMouseWheel.logIgnored(now, skipped)) {
      qDebug().noquote() << QStringLiteral("3D mouse: wheel ignored during a motion (delta %1, %2)%3")
                                .arg(event->angleDelta().x())
                                .arg(event->angleDelta().y())
                                .arg(skipped > 0 ? QStringLiteral(", %1 more not logged").arg(skipped) : QString());
    }
    return;
  }
  QOpenGLWidget::wheelEvent(event);
  stopTurntable(QStringLiteral("the wheel")); // the user navigates (mitcad#3249)
  closePickList(QStringLiteral("view moved")); // its items move (mitcad#1703)
  // A scroll ends a pointer move gesture (mitcad#2784): it is its own
  // drag, or a zoom about where the pointer is.
  endPointerMove();
  // Where the scroll goes (view/Navigation.hpp, navigationScrollRoute,
  // mitcad#4327): a trackpad's scroll in the schemes whose scroll follows
  // the table does what its row says, also on Windows, where a precision
  // touchpad's two-finger scroll comes as wheel messages a mouse wheel could
  // send and only two fingers on the pad tell it apart, with any keys.
  // The default mapping on Windows and Linux (mitcad#3794, GitHub
  // mitcad/Mitcad#1312): a two-finger scroll without keys that is surely a
  // touchpad's pans as in the Trackpad schemes (its table's row says Pan);
  // with keys, from a mouse wheel, or not to be told from a wheel's, it
  // zooms below as before. A key pressed during the pan ends its drag. The
  // evidence is asked once per event: the touchpad's watch counts the
  // answers.
  const bool trackpad = isTrackpadScroll(event);
  const auto anyKeys = Qt::ShiftModifier | Qt::ControlModifier | Qt::AltModifier | Qt::MetaModifier;
  const bool anyKey = (event->modifiers() & anyKeys) != Qt::NoModifier;
  const TouchpadScrollEvidence evidence = navigationScrollNeedsEvidence(m_navigation.scheme, trackpad, anyKey)
                                              ? touchpadScrollEvidence(event)
                                              : TouchpadScrollEvidence{};
  const ScrollRoute route = navigationScrollRoute(m_navigation.scheme, trackpad, anyKey, evidence);
  if (route == ScrollRoute::Table) {
    if (!trackpad && m_scrollMode == ScrollMode::None && event->phase() != Qt::ScrollEnd) {
      // The wheel delta tells whether the system turned the scroll
      // sideways under a key.
      qDebug().noquote() << QStringLiteral("Two-finger scroll follows the bindings table (%1, delta %2, %3)")
                                .arg(QLatin1String(touchpadScrollEvidenceName(evidence)))
                                .arg(event->angleDelta().x())
                                .arg(event->angleDelta().y());
    }
    trackpadScroll(event);
    return;
  }
  if (route == ScrollRoute::DefaultPan) {
    if (m_scrollMode == ScrollMode::None && event->phase() != Qt::ScrollEnd) {
      qDebug().noquote() << QStringLiteral("Default mapping: a two-finger scroll pans (%1)")
                                .arg(QLatin1String(touchpadScrollEvidenceName(evidence)));
    }
    trackpadScroll(event);
    return;
  }
  // Select Parent and Select Child (mitcad#5212): a mouse wheel with Ctrl
  // and Shift alone, while the window steps its selection, steps it once
  // per whole notch (a high-resolution wheel's messages add up) instead of
  // zooming. A trackpad's scroll and the wheel with other keys zoom below.
  if (!trackpad && selectionStepKeys(event->modifiers()) && m_selectionStep && m_selectionStepAvailable &&
      m_selectionStepAvailable()) {
    event->accept();
    const int notches = m_selectionStepNotches.add(selectionStepDelta(event->angleDelta(), event->inverted()),
                                                   static_cast<qint64>(event->timestamp()));
    for (int i = 0; i < std::abs(notches); ++i) {
      qDebug().noquote() << QStringLiteral("View wheel steps the selection %1")
                                .arg(notches > 0 ? QStringLiteral("up") : QStringLiteral("down"));
      m_selectionStep(notches > 0 ? 1 : -1);
    }
    return;
  }
  if (navigationPansRecognizedTouchpad(m_navigation.scheme) && m_scrollMode != ScrollMode::None) {
    endScrollDrag();
  }
  double steps = event->angleDelta().y() / 8.0;
  if (trackpad) {
    steps *= m_navigation.trackpadSpeed;
  }
  if (m_navigation.reverseZoom) {
    steps = -steps;
  }
  // A mouse wheel's steps glide over the next frames (mitcad#3367); a
  // trackpad's scroll is fine enough as it comes.
  if (!trackpad && smoothWheelZoom()) {
    glideWheelZoom(steps, m_navigation.zoomToCursor
                              ? std::optional<NCollection_Vec2<int>>(toDevicePixels(event->position()))
                              : std::nullopt);
    return;
  }
  const bool zoomed = m_navigation.zoomToCursor
                          ? UpdateZoom(Aspect_ScrollDelta(toDevicePixels(event->position()), steps))
                          : UpdateZoom(Aspect_ScrollDelta(steps));
  if (zoomed) {
    navigationStep();
    requestFrame();
  }
}

// The trackpad schemes: a two-finger scroll pans, with the chosen orbit key
// (Alt or Shift) it orbits, with the other key or Ctrl (Cmd on macOS) it
// zooms. Pan and orbit are one drag of the left button (with keys no one
// presses, kScrollPan and kScrollOrbit) that
// lasts until the scroll pauses, a pan's momentum included (an orbit has
// none, it stops with the fingers): the view handles it as a
// mouse drag, about the same centre and with the orbit's Z lock, and no
// step between two frames is lost; an orbit's drag glides after the scroll
// over a few frames (stepScrollGlide). Each event asks for a frame; it is not
// drawn here. A scroll's end lets the button up at once, whether or not it
// moves too (macOS: an end without momentum keeps its delta, mitcad#1572).
//
// A real mouse button held on the view owns OCCT's buttons (mitcad#1572: a
// trackpad clicked with one finger and scrolled with another, a Magic
// Mouse's surface): a pan or orbit scroll then would replace the press with
// the scroll's drag, dropping the click. It is refused, and so is the rest
// of that scroll, also after the button is up; a zoom goes on.
void OcctViewer::trackpadScroll(QWheelEvent* event) {
  event->accept();
  const bool ends = event->phase() == Qt::ScrollEnd;
  m_scrollStamp = event->timestamp();
  if (event->phase() == Qt::ScrollBegin) {
    endScrollDrag(); // a new gesture: the momentum of the last one ends
    m_scrollRefused = false;
  }
  const QPointF delta = scrollPixels(event) * m_navigation.trackpadSpeed;
  if (delta.isNull()) {
    // A trackpad ends with a phase-only event: its synthetic button must
    // go up now, rather than waiting for the quiet-time fallback.
    if (ends) {
      endScrollDrag();
      m_scrollRefused = false;
    }
    return;
  }
  const Qt::KeyboardModifiers keys = event->modifiers();
  const NavigationAction action = navigationAction(m_navigation, NavigationInput::TrackpadScroll, keys);
  ScrollMode mode = action == NavigationAction::Orbit ? ScrollMode::Orbit
                    : action == NavigationAction::Pan ? ScrollMode::Pan
                    : action == NavigationAction::Zoom ? ScrollMode::Zoom : ScrollMode::None;
  if (event->phase() == Qt::ScrollMomentum && m_scrollMode != ScrollMode::None) {
    mode = m_scrollMode; // the inertia goes on as it began, whatever the keys do now
  }
  // An orbit stops with the fingers, as a mouse orbit stops with the mouse:
  // macOS's momentum after it is refused, whatever keys it has, until it
  // ends or pauses (pans and zooms keep theirs). Qt may send the momentum's
  // start as a new scroll right after the orbit's end (qnsview_mouse.mm),
  // so a scroll that begins with a delta that soon after, with the cursor
  // where the orbit was, is the momentum too.
  const QPointF sinceOrbit = event->position() - m_scrollOrbitEndAt;
  const bool orbitJustEnded = m_scrollMode == ScrollMode::None && m_scrollOrbitEnded.isValid() &&
                              std::hypot(sinceOrbit.x(), sinceOrbit.y()) < 1.0;
  const bool orbitMomentum =
      (event->phase() == Qt::ScrollMomentum &&
       (m_scrollMode == ScrollMode::Orbit ||
        (orbitJustEnded && m_scrollOrbitEnded.elapsed() <= kScrollMomentumMilliseconds))) ||
      (event->phase() == Qt::ScrollBegin && orbitJustEnded &&
       event->timestamp() >= m_scrollOrbitEndStamp &&
       event->timestamp() - m_scrollOrbitEndStamp <= kScrollMomentumBeginMilliseconds);
  if (orbitMomentum) {
    endScrollDrag();
    m_scrollRefused = !ends;
    if (m_scrollRefused) {
      m_scrollTimer->start();
    }
    return;
  }
  if ((mode == ScrollMode::Pan || mode == ScrollMode::Orbit) &&
      (m_scrollRefused || m_buttonKeys || event->buttons() != Qt::NoButton)) {
    endScrollDrag();
    // Refused until this scroll ends or pauses (the quiet time clears it).
    m_scrollRefused = !ends;
    if (m_scrollRefused) {
      m_scrollTimer->start();
    }
    return;
  }
  scrollStep(mode, event->position(), delta, ends);
}

// A step of a scroll's pan, orbit or zoom (trackpadScroll, and the
// three-finger slide, threeFingerSlide): the drag begun, moved and with
// `ends` let up, or the zoom about `position`.
void OcctViewer::scrollStep(ScrollMode mode, const QPointF& position, const QPointF& delta, bool ends) {
  if (mode != m_scrollMode) {
    endScrollDrag();
  }
  if (mode == ScrollMode::None) {
    return;
  }
  m_scrollMode = mode;
  m_scrollTimer->start();
  navigationStep();
  if (mode == ScrollMode::Zoom) {
    m_scrollOrbitEnded.invalidate(); // a zoom's momentum is its own
    // Shift turns a vertical scroll into a horizontal one on some systems.
    const double along = std::abs(delta.y()) >= std::abs(delta.x()) ? delta.y() : delta.x();
    const double steps = (m_navigation.reverseZoom ? -along : along) * kScrollZoomPerPixel;
    const bool zoomed = m_navigation.zoomToCursor
                            ? UpdateZoom(Aspect_ScrollDelta(toDevicePixels(position), steps))
                            : UpdateZoom(Aspect_ScrollDelta(steps));
    if (zoomed) {
      requestFrame();
    }
    if (ends) {
      endScrollDrag();
    }
    return;
  }
  const Aspect_VKeyFlags flags = mode == ScrollMode::Orbit ? kScrollOrbit : kScrollPan;
  const qreal ratio = devicePixelRatioF();
  if (!m_scrollDragging) {
    // An orbit taken up where the last one ended, with the cursor where it
    // was: macOS's momentum of a flick, which Qt may send as a scroll of its
    // own, or the fingers put down again. It turns about the same point; a
    // new pick would take whatever the turned model has under the cursor
    // now, as far as the other end of a long part (the orbit then swung the
    // model away).
    const QPointF moved = position - m_scrollOrbitEndAt;
    m_scrollKeepsPivot = mode == ScrollMode::Orbit && m_lastOrbitPivot && m_scrollOrbitEnded.isValid() &&
                         m_scrollOrbitEnded.elapsed() <= kScrollPivotKeepMilliseconds &&
                         std::hypot(moved.x(), moved.y()) < 1.0;
    m_scrollStartAt = position;
    m_scrollDragging = true;
    m_navigationState.setScrollDrag(true);
    m_scrollPoint = position * ratio;
    m_scrollTarget = m_scrollPoint;
    m_scrollGlideClock.start();
    m_scrollSteps = 0;
    m_pointerInputPending = true;
    m_edgeRollSource = false; // a trackpad orbit never rolls (mitcad#5006)
    m_cubeOrbitSource = false; // it takes the orbit style (mitcad#5956)
    UpdateMouseButtons(devicePixel(m_scrollPoint), Aspect_VKeyMouse_LeftButton, flags, false);
  }
  const double step = std::hypot(delta.x(), delta.y()) / m_navigation.trackpadSpeed;
  m_scrollStepMin = m_scrollSteps == 0 ? step : std::min(m_scrollStepMin, step);
  m_scrollStepMax = m_scrollSteps == 0 ? step : std::max(m_scrollStepMax, step);
  ++m_scrollSteps;
  // A modest gain for the two-finger orbit; pan and mouse drags retain
  // their one-to-one motion. Apply it to momentum through the same path.
  const qreal gain = mode == ScrollMode::Orbit ? 1.3 : 1.0;
  // Reverse horizontal pan, Reverse vertical pan and Reverse scroll orbit
  // (mitcad#1873): the scroll's own directions, momentum included.
  const QPointF motion = scrollDragDelta(
      m_navigation, mode == ScrollMode::Orbit ? NavigationAction::Orbit : NavigationAction::Pan, delta);
  m_scrollTarget += motion * ratio * gain;
  if (mode == ScrollMode::Orbit) {
    stepScrollGlide(); // part of the step now, the rest with the next frames
  } else {
    m_scrollPoint = m_scrollTarget; // a pan keeps the content under the fingers
    UpdateMousePosition(devicePixel(m_scrollPoint), Aspect_VKeyMouse_LeftButton, flags, false);
  }
  cameraMoved();
  if (ends) {
    endScrollDrag(); // the last step is applied, the button goes up now
  }
  requestFrame();
}

void OcctViewer::endScrollDrag() {
  const ScrollMode mode = m_scrollMode;
  m_scrollMode = ScrollMode::None;
  m_scrollTimer->stop();
  if (!m_scrollDragging) {
    return;
  }
  const Aspect_VKeyFlags flags = mode == ScrollMode::Orbit ? kScrollOrbit : kScrollPan;
  if (m_scrollPoint != m_scrollTarget) {
    // What the orbit's glide had left: the view ends where the scroll did.
    m_scrollPoint = m_scrollTarget;
    UpdateMousePosition(devicePixel(m_scrollPoint), Aspect_VKeyMouse_LeftButton, flags, false);
    if (mode == ScrollMode::Orbit) {
      refineOrbit(m_scrollPoint);
    }
  }
  m_scrollDragging = false;
  m_scrollKeepsPivot = false;
  if (mode == ScrollMode::Orbit) {
    m_scrollOrbitEndAt = m_scrollStartAt;
    m_scrollOrbitEnded.start();
    m_scrollOrbitEndStamp = m_scrollStamp;
  } else {
    m_scrollOrbitEnded.invalidate(); // a pan moved the model under the cursor
  }
  m_navigationState.setScrollDrag(false); // ends with the next frame or the quiet time
  m_pointerInputPending = true;
  UpdateMouseButtons(devicePixel(m_scrollPoint), Aspect_VKeyMouse_NONE, flags, false);
  if (m_scrollSteps > 0) {
    qDebug().noquote() << QStringLiteral("Trackpad %1: %2 scroll step(s) of %3 to %4 pt")
                              .arg(mode == ScrollMode::Orbit ? QStringLiteral("orbit") : QStringLiteral("pan"))
                              .arg(m_scrollSteps)
                              .arg(m_scrollStepMin, 0, 'f', 1)
                              .arg(m_scrollStepMax, 0, 'f', 1);
    m_scrollSteps = 0;
  }
  requestFrame();
}

// The pointer move gesture (mitcad#2784, GitHub mitcad/Mitcad#737): with
// every pointer button up, the keys of a Pointer move row held (in the
// Pointer move preset Shift pans, Alt orbits, Ctrl + Shift zooms; Option and
// Command on macOS), a mouse or one finger on a trackpad moves the view.
// The first move with the keys begins the gesture where the pointer is: the
// left button pressed there with keys of the action's own (kMovePan,
// kMoveOrbit, kMoveZoom), so that the view pans, orbits (about the orbit
// center, by the orbit speed) or zooms up and down as a drag bound to the
// action does, from that point, without a jump. Other keys end it where it
// got to (the next move begins theirs), as do a press, a scroll, the pointer
// leaving the view and the view losing the keyboard or its window. A move
// without keys is the hover, as before.
bool OcctViewer::pointerMoveNavigation(const QMouseEvent* event) {
  if (event->buttons() != Qt::NoButton) {
    endPointerMove(); // a press ended it already; a release it never got
    return false;
  }
  const Qt::KeyboardModifiers keys =
      event->modifiers() & (Qt::ShiftModifier | Qt::ControlModifier | Qt::AltModifier);
  NavigationAction action = NavigationAction::None;
  if (keys != Qt::NoModifier) {
    action = navigationAction(m_navigation, NavigationInput::PointerMove, keys);
  }
  if (m_pointerMove && (m_pointerMove->action != action || m_pointerMove->keys != keys)) {
    endPointerMove();
  }
  if (action == NavigationAction::None) {
    return false;
  }
  const QPointF device = event->position() * devicePixelRatioF();
  const Aspect_VKeyFlags flags = pointerMoveFlags(action);
  if (!m_pointerMove) {
    // Not while something else holds the view's buttons: a lost release is
    // cleared by the hover's guards first (mouseMoveEvent).
    if (!pointerMoveAllowed(event->position(), keys) || PressedMouseButtons() != Aspect_VKeyMouse_NONE ||
        m_navigationState.buttons() || m_dragItem || m_cubePress || m_scrollDragging) {
      return false;
    }
    m_pointerMove = PointerMoveGesture{action, keys, device, 0};
    if (keys.testFlag(Qt::AltModifier)) {
      // Alt is the gesture's (mitcad#2985, GitHub mitcad/Mitcad#991): its
      // release opens no menu, also after the pointer left the view.
      MenuBarReveal::instance().altUsedByGesture();
    }
    resetOrbitWrap();
    m_edgeRollSource = true; // its orbit may roll near the edge (mitcad#5006)
    m_cubeOrbitSource = false; // and takes the orbit style (mitcad#5956)
    m_navigationState.setPointerMove(true);
    updateNavigation();
    m_pointerInputPending = true;
    UpdateMouseButtons(devicePixel(device), Aspect_VKeyMouse_LeftButton, flags, false);
    qDebug().noquote() << QStringLiteral("View pointer move: %1 started").arg(navigationActionName(action));
    requestFrame();
    return true;
  }
  m_pointerMove->point = device;
  ++m_pointerMove->steps;
  m_pointerInputPending = true;
  bool moved = UpdateMousePosition(devicePixel(device), Aspect_VKeyMouse_LeftButton, flags, false);
  // An orbit turns by the pointer's fractions of a pixel too.
  moved = refineOrbit(device) || moved;
  if (moved) {
    requestFrame();
  }
  return true;
}

bool OcctViewer::pointerMoveAllowed(const QPointF& position, Qt::KeyboardModifiers keys) const {
  if (m_view.IsNull() || m_view->Window().IsNull() || isCovered(position)) {
    return false;
  }
  // A sketch tool takes Shift and Alt (mitcad#2784, GitHub
  // mitcad/Mitcad#737). A 2D sketch tool whose alignment hints pause with
  // one key only (Pause alignment hints with, mitcad#4771, GitHub
  // mitcad/Mitcad#1539) leaves the gestures without that key to the view;
  // its pending point and preview stay and go on after the gesture.
  if (m_sketchInput) {
    if (!m_sketchHintKeyNavigation) {
      return false;
    }
    // Read as the gesture would start: a change in Preferences applies at once.
    const Qt::KeyboardModifiers pauseKeys = sketch::hintPauseKeys(sketch::hintPauseKey());
    const bool oneKey = pauseKeys == Qt::KeyboardModifiers(Qt::AltModifier) ||
                        pauseKeys == Qt::KeyboardModifiers(Qt::ShiftModifier);
    if (!oneKey || (keys & pauseKeys) != Qt::NoModifier) {
      return false;
    }
  }
  // The window the view is in is the active one (or a floating panel's of
  // it, as deactivated() counts it), and the keys are not typing.
  const QWidget* host = GlassCard::hostWindow(this);
  const QWidget* active = QApplication::activeWindow();
  if (active == nullptr || (active != host && GlassCard::keyboardHost(active) != host)) {
    return false;
  }
  // A 2D sketch tool's value fields float over the view and take the
  // keyboard after its first point (the Line tool's length and angle): the
  // pointer moves of the key left free still navigate (mitcad#4771).
  const QWidget* focus = QApplication::focusWidget();
  return !PreviewHold::editsText(focus) || (m_sketchInput && focus != nullptr && isAncestorOf(focus));
}

void OcctViewer::endPointerMove() {
  if (!m_pointerMove) {
    return;
  }
  const PointerMoveGesture gesture = *m_pointerMove;
  m_pointerMove.reset();
  m_navigationState.setPointerMove(false); // ends with the next frame
  m_pointerInputPending = true;
  UpdateMouseButtons(devicePixel(gesture.point), Aspect_VKeyMouse_NONE, pointerMoveFlags(gesture.action), false);
  qDebug().noquote() << QStringLiteral("View pointer move: %1 ended after %2 move(s)")
                            .arg(navigationActionName(gesture.action))
                            .arg(gesture.steps);
  requestFrame();
  if (!m_navigationTimer->isActive()) {
    m_navigationTimer->start(kReleaseFrameMilliseconds);
  }
}

// The orientation cube's Pan and Zoom controls (mitcad#3794,
// OcctViewerCubeNavigate.cpp): their drag is the pointer move gesture's
// (the left button with kMovePan or kMoveZoom, which no key gives), so the
// view pans or zooms up and down as a drag bound to the action does, by the
// pan and zoom speeds, whatever the mouse mapping binds.
void OcctViewer::cubeNavigateButton(NavigationAction action, const QPointF& device, bool down) {
  m_pointerInputPending = true;
  UpdateMouseButtons(devicePixel(device), down ? Aspect_VKeyMouse_LeftButton : Aspect_VKeyMouse_NONE,
                     pointerMoveFlags(action), false);
}

bool OcctViewer::cubeNavigateStep(NavigationAction action, const QPointF& device) {
  m_pointerInputPending = true;
  return UpdateMousePosition(devicePixel(device), Aspect_VKeyMouse_LeftButton, pointerMoveFlags(action), false);
}

void OcctViewer::stepScrollGlide() {
  if (!m_scrollDragging || m_scrollMode != ScrollMode::Orbit || m_scrollPoint == m_scrollTarget) {
    m_scrollGlideClock.start(); // the next step's time starts now
    return;
  }
  const double elapsed = std::clamp(static_cast<double>(m_scrollGlideClock.restart()),
                                    kScrollGlideMinMilliseconds, kScrollGlideFrameMilliseconds);
  const QPointF left = m_scrollTarget - m_scrollPoint;
  const QPointF step = left * (1.0 - std::exp(-elapsed / kScrollGlideMilliseconds));
  const QPointF rest = left - step;
  // The rest at once below a twentieth of a pixel (refineOrbit
  // passes fractions of a pixel on).
  m_scrollPoint = std::hypot(rest.x(), rest.y()) < 0.05 ? m_scrollTarget : m_scrollPoint + step;
  UpdateMousePosition(devicePixel(m_scrollPoint), Aspect_VKeyMouse_LeftButton, kScrollOrbit, false);
  refineOrbit(m_scrollPoint);
  cameraMoved();
  navigationStep();
  requestFrame(); // the next frame steps again
}

// Smooth wheel zoom (mitcad#3367): with Smooth view transitions on, unless
// the system asks for reduced motion (read once per activation of the
// window: on Linux it may start a process).
bool OcctViewer::smoothWheelZoom() {
  if (!m_navigation.animate) {
    return false;
  }
  if (!m_reducedMotion) {
    m_reducedMotion = reducedMotion();
  }
  return !*m_reducedMotion;
}

// A wheel step of `steps` (the view's zoom step, its direction set) joins
// what is left of the glide, about `at` (device pixels) from now on; the
// next frames zoom it (stepWheelGlide). A camera moved otherwise since the
// glide's last frame drops the glide's rest first: the new step starts from
// where the camera is.
void OcctViewer::glideWheelZoom(double steps, const std::optional<NCollection_Vec2<int>>& at) {
  if (steps == 0.0) {
    return;
  }
  if (m_fitPending) {
    // A fit asked for before this step (F6, then the wheel before the next
    // frame, mitcad#3926) is made first, and the step zooms the fitted view,
    // as a wheel without the glide does (its zoom waits for the frame, which
    // fits first). Left to the frame, the fit moved the camera under the
    // glide and dropped the whole step: the view stayed at the fit.
    applyPendingFit();
    cameraMoved();
  }
  if (m_wheelGlide.active() && wheelGlideCameraMoved()) {
    endWheelGlide(QStringLiteral("glide dropped, the camera moved otherwise"));
  }
  if (!ViewAnimation()->IsStopped()) {
    // The wheel stops a camera glide where it got to, as its zoom at once
    // did (AIS_ViewController::handleZoom); one that starts later stops
    // the wheel's glide instead (stepWheelGlide).
    AbortViewAnimation();
  }
  if (!m_wheelGlide.active()) {
    m_wheelGlideClock.start(); // the first frame's share counts from this step
    m_wheelGlideSteps = 0;
    m_wheelGlideFrames = 0;
    m_wheelGlideLog = 0.0;
  }
  if (m_wheelGlideCamera.IsNull()) {
    m_wheelGlideCamera = new Graphic3d_Camera();
  }
  m_wheelGlideCamera->Copy(m_view->Camera());
  m_wheelGlide.add(steps);
  ++m_wheelGlideSteps;
  m_wheelGlideAt = at;
  if (!m_wheelGlide.active()) {
    // A step the other way took off exactly what was left, before a frame
    // took any of it (mitcad#3487): the glide ends here, logged as any
    // other, the view where it was.
    endWheelGlide(QStringLiteral("glided"));
  }
  navigationStep();
  requestFrame();
}

// Whether something other than the glide moved the camera since its last
// frame (or its last wheel step).
bool OcctViewer::wheelGlideCameraMoved() const {
  return !m_wheelGlideCamera.IsNull() && cameraMovedFrom(cameraPose(*m_wheelGlideCamera), *m_view->Camera());
}

// Hands `steps` of the glide to this frame's view events, about the cursor
// of the last wheel step when Zoom about the cursor was on.
void OcctViewer::zoomWheelGlide(double steps) {
  if (steps == 0.0) {
    return;
  }
  if (m_wheelGlideAt) {
    UpdateZoom(Aspect_ScrollDelta(*m_wheelGlideAt, steps));
  } else {
    UpdateZoom(Aspect_ScrollDelta(steps));
  }
  ++m_wheelGlideFrames;
  m_wheelGlideLog += WheelZoomGlide::logOf(steps);
  navigationStep();
}

// The glide's end, logged with its wheel steps, its frames and the zoom it
// handed out (above 1 in, below 1 out): the UI tests read it.
void OcctViewer::endWheelGlide(const QString& how) {
  m_wheelGlide.drop();
  qDebug().noquote() << QStringLiteral("View wheel zoom %1: %2 wheel step(s) over %3 frame(s), zoom factor %4")
                            .arg(how)
                            .arg(m_wheelGlideSteps)
                            .arg(m_wheelGlideFrames)
                            .arg(std::exp(m_wheelGlideLog), 0, 'f', 4);
}

// A frame's share of the wheel's glide, by the time since the last one,
// zoomed by this frame's view events. A camera moved otherwise since the
// glide's last frame (a fit, a turn, Look At, a view command, the 3D mouse)
// or a camera glide under way (the zoom would stop it) drops the rest:
// that move takes over.
void OcctViewer::stepWheelGlide() {
  if (!m_wheelGlide.active()) {
    return;
  }
  if (wheelGlideCameraMoved() || !ViewAnimation()->IsStopped()) {
    endWheelGlide(QStringLiteral("glide dropped, the camera moved otherwise"));
    return;
  }
  // A UI test may count each frame as a fixed time (m_wheelGlideTestFrameMs,
  // mitcad#3487), so that its glide takes the same frames under any load.
  const double elapsed = m_wheelGlideTestFrameMs > 0.0
                             ? m_wheelGlideTestFrameMs
                             : static_cast<double>(m_wheelGlideClock.nsecsElapsed()) / 1.0e6;
  m_wheelGlideClock.start();
  zoomWheelGlide(m_wheelGlide.step(elapsed));
  if (m_wheelGlide.active()) {
    requestFrame(); // the next frame steps again
  } else {
    endWheelGlide(QStringLiteral("glided"));
  }
}

// The rest of the wheel's glide at once, zoomed by the next frame (Smooth
// view transitions turned off, the camera settled), unless the camera moved
// otherwise since the glide's last frame: then it is dropped.
void OcctViewer::finishWheelGlide() {
  if (!m_wheelGlide.active()) {
    return;
  }
  if (wheelGlideCameraMoved()) {
    endWheelGlide(QStringLiteral("glide dropped, the camera moved otherwise"));
    return;
  }
  zoomWheelGlide(m_wheelGlide.finish());
  endWheelGlide(QStringLiteral("glide finished at once"));
  requestFrame();
}

// OCCT takes a drag's position in whole device pixels, and a pixel of an
// orbit turns a model far from the orbit's centre (a long one seen along its
// length) by several pixels: the orbit went in visible steps however finely
// the trackpad scrolled or the pointer moved. Its target is a point of
// doubles, which OCCT sets from the press point, the whole pixels and the
// orbit speed; it is set here in the same way from the exact position.
bool OcctViewer::refineOrbit(const QPointF& device) {
  if (myMouseActiveGesture != AIS_MouseGesture_RotateOrbit) {
    return false;
  }
  auto& orbit = ChangeInputBuffer(AIS_ViewInputBufferType_UI).OrbitRotation;
  const NCollection_Vec2<double> press(myMousePressPoint.x(), myMousePressPoint.y());
  const NCollection_Vec2<double> at(device.x(), device.y());
  orbit.PointTo = press + (at - press) * static_cast<double>(OrbitAcceleration());
  orbit.ToRotate = true;
  return true;
}

// A pinch zooms towards the fingers (about the middle where the zoom is not
// set to the cursor), a rotation rolls the view and a two-finger double tap
// fits everything, in every scheme. The pinch's direction is the fingers',
// the reverse-zoom setting is for the wheel only.
void OcctViewer::nativeGesture(QNativeGestureEvent* event) {
  event->accept();
  switch (event->gestureType()) {
  case Qt::ZoomNativeGesture:
  case Qt::RotateNativeGesture:
  case Qt::SmartZoomNativeGesture:
    stopTurntable(QStringLiteral("a gesture")); // the user navigates (mitcad#3249)
    break;
  default:
    break;
  }
  switch (event->gestureType()) {
  case Qt::ZoomNativeGesture: {
    const double steps = event->value() * kPinchZoomSteps; // the increment of the magnification
    const bool zoomed = m_navigation.zoomToCursor
                            ? AIS_ViewController::UpdateZoom(Aspect_ScrollDelta(toDevicePixels(event->position()), steps))
                            : AIS_ViewController::UpdateZoom(Aspect_ScrollDelta(steps));
    if (zoomed) {
      cameraMoved();
      navigationStep();
      requestFrame();
    }
    break;
  }
  case Qt::RotateNativeGesture:
    rollView(event->value());
    break;
  case Qt::SmartZoomNativeGesture:
    fitAll();
    break;
  case Qt::PanNativeGesture:
    // Three fingers slid (mitcad#3398): Linux's platforms give a swipe of
    // three or more fingers as pan steps with their count; two fingers are
    // a scroll, four or more are left to the desktop's own use. On Windows
    // the same steps come from a precision touchpad's reports (mitcad#3624,
    // routeTouchpadStep).
    if (event->fingerCount() == 3) {
      threeFingerSlide(event->position(), event->delta(), event->timestamp());
    }
    break;
  case Qt::BeginNativeGesture:
  case Qt::EndNativeGesture:
    // A gesture's begin or end, whatever its fingers (its end often counts
    // none): the three-finger slide's drag goes up.
    if (m_threeFingerSlide) {
      m_threeFingerSlide = false;
      endScrollDrag();
    }
    break;
  default: // the system's swipe
    break;
  }
}

#ifdef Q_OS_MACOS
void OcctViewer::finishMacThreeFingerSlide() {
  if (m_threeFingerSlide) {
    m_threeFingerSlide = false;
    endScrollDrag();
  }
  // Raw contacts have no momentum. A two-finger scroll after this slide
  // can begin right away without being mistaken for the orbit's momentum.
  m_scrollOrbitEnded.invalidate();
}

void OcctViewer::resetMacTrackpadTouch() {
  if (m_macThreeFingerTracker.sliding()) {
    finishMacThreeFingerSlide();
  }
  m_macThreeFingerTracker.reset();
  m_macTrackpadDevice = nullptr;
}

// Qt's Cocoa plugin projects the trackpad positions into screen coordinates:
// their differences are still distances in NSTouch.deviceSize's 72-dpi
// points. Reuse the same contact tracker and gain as the precision touchpad.
bool OcctViewer::macTrackpadTouch(QTouchEvent* event) {
  const QPointingDevice* device = event->pointingDevice();
  if (!device || device->type() != QInputDevice::DeviceType::TouchPad) {
    return false;
  }
  event->accept();
  if (!m_macTrackpadDevice && event->type() == QEvent::TouchBegin && !event->points().isEmpty()) {
    m_macTrackpadDevice = device;
    m_macTrackpadStartAt = mapFromGlobal(event->points().front().globalPosition());
  }
  if (device != m_macTrackpadDevice) {
    return true;
  }
  if (event->type() == QEvent::TouchCancel || event->type() == QEvent::TouchEnd) {
    resetMacTrackpadTouch();
    return true;
  }
  if (navigationAction(m_navigation, NavigationInput::ThreeFingerScroll, Qt::NoModifier) ==
      NavigationAction::None) {
    return true;
  }

  constexpr double millimetersPerPoint = 25.4 / 72.0;
  std::vector<TouchpadContact> contacts;
  contacts.reserve(static_cast<std::size_t>(event->points().size()));
  for (const auto& point : event->points()) {
    contacts.push_back({point.id(), point.state() != QEventPoint::State::Released,
                        point.globalPosition().x() * millimetersPerPoint,
                        point.globalPosition().y() * millimetersPerPoint});
  }
  const ThreeFingerStep step = m_macThreeFingerTracker.frame(contacts);
  if (step.kind == ThreeFingerStep::Kind::End) {
    finishMacThreeFingerSlide();
  } else if (step.kind != ThreeFingerStep::Kind::None) {
    threeFingerSlide(m_macTrackpadStartAt, QPointF(step.dx, step.dy), event->timestamp());
  }
  return true;
}
#endif

// The three-finger slide (mitcad#3398, GitHub mitcad/Mitcad#1084): what the
// navigation's Three-finger scroll row says, whatever keys are held (the
// row has none), as the two-finger scroll's pan, orbit or zoom
// (scrollStep: the same drag, speed and reversed directions), so that a
// pinch, a two-finger scroll and three fingers can zoom, pan and orbit with
// one hand. Unassigned, the default, it does nothing. A mouse button held
// on the view keeps OCCT's buttons (mitcad#1572), so a pan or an orbit then
// waits until it is up. A pause of the fingers lets the drag up as a
// scroll's does (kScrollEndMilliseconds); the gesture's end lets it up at
// once.
void OcctViewer::threeFingerSlide(const QPointF& position, const QPointF& delta, quint64 timestamp) {
  const NavigationAction action =
      navigationAction(m_navigation, NavigationInput::ThreeFingerScroll, Qt::NoModifier);
  const ScrollMode mode = action == NavigationAction::Orbit ? ScrollMode::Orbit
                          : action == NavigationAction::Pan ? ScrollMode::Pan
                          : action == NavigationAction::Zoom ? ScrollMode::Zoom : ScrollMode::None;
  const bool buttonHeld = m_buttonKeys.has_value() || QGuiApplication::mouseButtons() != Qt::NoButton;
  if (mode == ScrollMode::None || (mode != ScrollMode::Zoom && buttonHeld)) {
    if (m_threeFingerSlide) {
      m_threeFingerSlide = false;
      endScrollDrag();
    }
    return;
  }
  const QPointF step = delta * m_navigation.trackpadSpeed;
  if (step.isNull()) {
    return;
  }
  if (!m_threeFingerSlide) {
    stopTurntable(QStringLiteral("a gesture")); // the user navigates (mitcad#3249)
    closePickList(QStringLiteral("view moved")); // its items move (mitcad#1703)
    endPointerMove(); // as a scroll ends it (mitcad#2784)
    endScrollDrag();  // a two-finger scroll's drag, if one was still down
    m_scrollRefused = false;
    m_threeFingerSlide = true;
    qDebug().noquote() << QStringLiteral("Trackpad: three-finger slide %1").arg(navigationActionName(action));
  }
  m_scrollStamp = timestamp;
  scrollStep(mode, position, step, false);
}

void OcctViewer::rollView(double degrees) {
  if (m_navigation.constrainedOrbit() || degrees == 0.0) {
    return; // an orbit with Z up would turn it back
  }
  AbortViewAnimation();
  const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
  // The up vector turns against the content: clockwise fingers roll the view clockwise.
  camera->SetUp(camera->Up().Rotated(gp_Ax1(gp_Pnt(), camera->Direction()),
                                     -kRollDirection * qDegreesToRadians(degrees)));
  camera->OrthogonalizeUp();
  m_view->Invalidate();
  cameraMoved();
  navigationStep();
  requestFrame();
}

void OcctViewer::turnView(double right, double up) {
  if (m_view->Window().IsNull() || (right == 0.0 && up == 0.0)) {
    return;
  }
  // An arrow key takes the view over from View › Turntable (mitcad#3249).
  stopTurntable(QStringLiteral("an arrow key"));
  // From where a glide still running goes (a cube face clicked or a named
  // view just before), not from its half-way camera (mitcad#2527).
  settleCamera();
  const occ::handle<Graphic3d_Camera>& camera = m_view->Camera();
  try {
    // About the centre a mouse orbit turns about (mitcad#1791: the fixed
    // center, or with Orbit center Cursor the model point under the cursor
    // when it is over the view); with a constrained orbit about Z, which
    // then stays up.
    std::optional<NCollection_Vec2<int>> cursor;
    const QPoint pointer = mapFromGlobal(QCursor::pos());
    if (rect().contains(pointer) && !cubeArea().contains(pointer)) {
      cursor = toDevicePixels(pointer);
    }
    const gp_Pnt centre = orbitPivot(cursor);
    const gp_Dir vertical = m_navigation.constrainedOrbit() ? gp_Dir(0.0, 0.0, 1.0) : camera->Up();
    if (!turnCamera(*camera, centre, vertical, right, up)) {
      return;
    }
  } catch (const Standard_Failure& failure) {
    qWarning().noquote() << QStringLiteral("View turn failed: %1").arg(QString::fromUtf8(failure.what()));
    return;
  }
  m_view->Invalidate();
  cameraMoved();
  navigationStep();
  requestFrame();
  userNavigated(NavigationAction::Orbit); // the arrow keys orbit (mitcad#2369)
}

void OcctViewer::keyPressEvent(QKeyEvent* event) {
  // Escape during a mouse gesture ends it without its command
  // (mitcad#3225); the button's release then does nothing.
  if (event->key() == Qt::Key_Escape && m_gesture.armed()) {
    cancelMouseGesture("Escape");
    event->accept();
    return;
  }
  if (event->key() == Qt::Key_Escape && m_planeDragHeld && !m_planeDragCancelled) {
    cancelPlaneDrag("Escape"); // mitcad#3997
    event->accept();
    return;
  }
  if (event->key() == Qt::Key_F4 && !event->isAutoRepeat()) {
    m_orbitKey = true;
  }
  QOpenGLWidget::keyPressEvent(event);
}

void OcctViewer::keyReleaseEvent(QKeyEvent* event) {
  if (event->key() == Qt::Key_F4 && !event->isAutoRepeat()) {
    m_orbitKey = false;
  }
  QOpenGLWidget::keyReleaseEvent(event);
}

void OcctViewer::contextLazyMoveTo(const occ::handle<AIS_InteractiveContext>& context,
                                   const occ::handle<V3d_View>& view, const NCollection_Vec2<int>& point) {
  // What lies under the cursor is found here, while a frame is drawn.
  ScopedTiming timing("hover");
  const bool picks = myPrevMoveTo != point;
  {
    // Each owner under the cursor tested once, whoever asks (mitcad#5721):
    // the filter asks of each in turn, and a face or a body asks of every
    // edge beside it.
    const PixelAccepts pixel(this);
    AIS_ViewController::contextLazyMoveTo(context, view, point);
  }
  if (picks && timingLogged()) {
    // What the pick ranked, for UI tests (mitcad#5721).
    const PickCost cost = pickCost(context);
    timing.setDetail(QStringLiteral("%1 item(s) under the pointer, %2 object(s) looked up")
                         .arg(cost.hits)
                         .arg(cost.objectsAsked));
  }
}

// OCCT picks the hover once per frame, where the pointer last moved, and in
// a frame whose camera moved again where it rests (mitcad#3481, GitHub
// mitcad/Mitcad#986). While the camera is navigated that pick follows
// nothing the user rests on: it is held back, and asked once where the
// pointer is when the navigation ends (resumeHover). A click's own pick
// (handleSelectionPick) and an object drag's start are not the hover's and
// go on as before.
void OcctViewer::handleDynamicHighlight(const occ::handle<AIS_InteractiveContext>& context,
                                        const occ::handle<V3d_View>& view) {
  if (myGL.MoveTo.ToHilight && !myGL.Dragging.ToStart && hoverHeldBack()) {
    myGL.MoveTo.ToHilight = false;
    m_hoverHeldBack = true;
  }
  const bool picks = myGL.MoveTo.ToHilight;
  AIS_ViewController::handleDynamicHighlight(context, view);
  // The cube's part under the pointer as the hover highlights it, when it
  // changes, for UI tests (mitcad#5886: a body in the cube's place hovers
  // by its regions): "Orientation cube hover front", "... hover none".
  if (picks && qEnvironmentVariableIsSet("MITCAD_LOG_ORIENTATION_CUBE")) {
    const auto owner = occ::handle<AIS_ViewCubeOwner>::DownCast(context->DetectedOwner());
    const int part = owner.IsNull() ? -1 : static_cast<int>(owner->MainOrientation());
    if (part != m_cubeHoverLogged) {
      m_cubeHoverLogged = part;
      qDebug().noquote() << QStringLiteral("Orientation cube hover %1")
                                .arg(part < 0 ? QStringLiteral("none")
                                              : cubeName(static_cast<V3d_TypeOfOrientation>(part)));
    }
  }
}

// OCCT draws the window selection's rectangle as its rubber band, in one
// look for both directions. Before each frame that shows it, the band takes
// the look of the direction the pointer is in now (view/WindowBoxLook.hpp,
// shared with the drawing sheet's box): a solid outline to the right of the
// press point, a dashed one to the left, in the selection's colour over a
// faint fill. What each direction selects is decided at the release as
// before (mouseReleaseEvent). The look as OCCT holds it is logged when it
// changes: "3D view window selection: <window|crossing> outline (...)".
void OcctViewer::handleSelectionPoly(const occ::handle<AIS_InteractiveContext>& context,
                                     const occ::handle<V3d_View>& view) {
  const bool band = myGL.Selection.Tool == AIS_ViewSelectionTool_RubberBand && !myGL.Selection.Points.IsEmpty() &&
                    !myRubberBand.IsNull();
  if (band) {
    const bool crossing = windowBoxCrossing(myGL.Selection.Points.First().x(), myGL.Selection.Points.Last().x());
    const WindowBoxLook look = windowBoxLook(m_selectionLook.color, crossing);
    const double ratio = lineRatio();
    myRubberBand->SetLineColor(occtColor(look.line));
    myRubberBand->SetLineType(crossing ? Aspect_TOL_DASH : Aspect_TOL_SOLID);
    myRubberBand->SetLineWidth(kWindowBoxLineWidth * ratio);
    // The dashes as long on a high-density screen as on another.
    const long factor = std::lround(ratio);
    myRubberBand->Attributes()->LineAspect()->Aspect()->SetLineStippleFactor(
        static_cast<uint16_t>(std::clamp(factor, 1L, 256L)));
    myRubberBand->SetFilling(occtColor(look.fill), 1.0 - look.fill.alphaF());
    const QString shown = QStringLiteral("%1 outline (%2 %3, %4 px; fill %5 alpha %6)")
                              .arg(look.name(),
                                   myRubberBand->LineType() == Aspect_TOL_DASH    ? QStringLiteral("dashed")
                                   : myRubberBand->LineType() == Aspect_TOL_SOLID ? QStringLiteral("solid")
                                                                                  : QStringLiteral("other"),
                                   qtColor(myRubberBand->LineColor()).name())
                              .arg(myRubberBand->LineWidth())
                              .arg(qtColor(myRubberBand->FillColor()).name())
                              .arg(qRound((1.0 - myRubberBand->FillTransparency()) * 255.0));
    if (shown != m_windowBandLook) {
      m_windowBandLook = shown;
      qDebug().noquote() << QStringLiteral("3D view window selection: %1").arg(shown);
    }
  } else {
    m_windowBandLook.clear(); // the next drag logs its look again
  }
  if (myGL.Selection.ToApplyTool && myGL.Selection.Tool == AIS_ViewSelectionTool_RubberBand) {
    const bool crossing = m_windowSelecting && m_windowCrossing;
    orderWindowCorners(crossing);
    qDebug().noquote() << QStringLiteral("3D view window selection applied: %1")
                              .arg(crossing ? QStringLiteral("crossing") : QStringLiteral("window"));
  }
  // The window's own pick applied in this call (its release, mouseReleaseEvent;
  // OCCT reports it through OnSelectionChanged before returning).
  const bool applying = myGL.Selection.ToApplyTool && m_windowPick;
  if (!applying) {
    AIS_ViewController::handleSelectionPoly(context, view);
    return;
  }
  // OCCT highlights each owner it selects with a presentation of its own,
  // made for each face, edge and vertex the window holds and kept with the
  // owner, while OnSelectionChanged clears that selection at once and the
  // view draws the selection itself (setHighlights): over a dense corner of
  // a large assembly one presentation for each face, edge and vertex there,
  // built on the UI thread and kept, more with each new region
  // (mitcad#5721).
  // The window selects without them; the hover it clears as before.
  const bool hilight = context->AutomaticHilight();
  if (hilight) {
    context->ClearDetected(false);
    context->SetAutomaticHilight(false);
  }
  std::unordered_map<const SelectMgr_EntityOwner*, std::optional<SelectionItem>> names;
  m_windowNames = &names;
  m_windowKindsDeferred = m_windowSelecting && m_windowKeepsOneKind && m_windowKeepsOneKind();
  const auto restore = qScopeGuard([this, &context, hilight] {
    m_windowNames = nullptr;
    m_windowKindsDeferred = false;
    if (hilight) {
      context->SetAutomaticHilight(true);
    }
  });
  // The pick changes nothing the kept scene shows: OCCT takes the rubber
  // band away, which lies in an immediate layer, and highlights nothing. It
  // invalidates every view all the same, for highlights that are not made
  // here, and the whole scene was drawn once more as it was before the
  // selection was applied and drawn (over a second on a large assembly under
  // a software renderer, mitcad#5721). A scene that was valid stays so.
  const bool sceneKept = !view->IsInvalidated() && !myRubberBand.IsNull() &&
                         view->Viewer()->ZLayerSettings(myRubberBand->ZLayer()).IsImmediate();
  AIS_ViewController::handleSelectionPoly(context, view);
  if (sceneKept) {
    if (const auto own = occ::handle<BodyStencilView>::DownCast(view->View()); !own.IsNull()) {
      own->keepScene();
      view->InvalidateImmediate(); // the band goes in this frame
      qDebug().noquote() << QStringLiteral("Window pick: the scene kept, not drawn again");
    }
  }
}

// OCCT applies the window (AIS_ViewController::handleSelectionPoly) with
// overlap detection it sets itself, from the band's vertical direction: a
// band whose first corner lies below its last one (dragged up) also takes
// what it crosses, whatever MitCad chose at the release (mitcad#5997: a
// drag to the right and up took what it touched, one to the left and down
// only what lay inside, in sketch mode and for the 3D view's edges and
// faces alike). The band's first and last corners trade their heights here
// so that OCCT reads the direction MitCad decided (to the left: crossing);
// the rectangle stays the same. A band of no height has no vertical
// direction: a crossing makes it one pixel high, so that it can take what
// it crosses.
void OcctViewer::orderWindowCorners(bool crossing) {
  NCollection_Sequence<NCollection_Vec2<int>>& points = myGL.Selection.Points;
  if (points.Size() >= 2) {
    NCollection_Vec2<int>& first = points.ChangeFirst();
    NCollection_Vec2<int>& last = points.ChangeLast();
    if (first.y() == last.y() && crossing) {
      ++first.y();
    } else if ((first.y() > last.y()) != crossing) {
      std::swap(first.y(), last.y());
    }
    return;
  }
  // No points of this frame: the band as the last frame set it, its
  // corners as OCCT reads them (the first and the third, y up).
  if (myRubberBand.IsNull()) {
    return;
  }
  const NCollection_Sequence<NCollection_Vec2<int>>& corners = myRubberBand->Points();
  if (corners.Size() != 4) {
    return;
  }
  const int left = corners.Value(1).x();
  const int right = corners.Value(3).x();
  // In the band's y (up), OCCT's crossing is a first corner lower on the
  // screen than the last one: the smaller y.
  const int top = std::max(corners.Value(1).y(), corners.Value(3).y());
  int bottom = std::min(corners.Value(1).y(), corners.Value(3).y());
  if (top == bottom && crossing) {
    --bottom;
  }
  if (crossing) {
    myRubberBand->SetRectangle(left, bottom, right, top);
  } else {
    myRubberBand->SetRectangle(left, top, right, bottom);
  }
}

bool OcctViewer::hoverHeldBack() const {
  const bool viewButtonsHeld = PressedMouseButtons() != Aspect_VKeyMouse_NONE;
  // A button held that the view does not navigate with (sketch input's left
  // button, viewButtons): the sketch tool's drag hovers as before.
  if (m_navigationState.buttons() && !viewButtonsHeld) {
    return false;
  }
  // A press, or a wheel step, that came with the move before this frame:
  // the orbit, pan or zoom it starts, before the navigation's state was
  // evaluated again.
  return m_navigationState.moving() || viewButtonsHeld || m_pointerMove.has_value() ||
         m_navigationState.quietLeft(m_navigationClock.elapsed()) > 0;
}

void OcctViewer::resumeHover() {
  if (!m_hoverHeldBack) {
    return;
  }
  m_hoverHeldBack = false;
  // Where the view last had the pointer, while it is still over the view, no
  // button is held and no card over the view covers it.
  const qreal ratio = devicePixelRatioF();
  const NCollection_Vec2<int>& last = LastMousePosition();
  const QPointF at(last.x() / ratio, last.y() / ratio);
  if (!underMouse() || !QRectF(rect()).contains(at) || isCovered(at) ||
      QGuiApplication::mouseButtons() != Qt::NoButton || PressedMouseButtons() != Aspect_VKeyMouse_NONE) {
    return;
  }
  // The same pick a move there asks for, in the next frame: the camera moved
  // under the pointer since the last one.
  ResetPreviousMoveTo();
  if (UpdateMousePosition(last, Aspect_VKeyMouse_NONE, viewFlags(pressKeys(m_pointerModifiers)), false)) {
    m_hoverMoved = true;
    requestFrame();
  }
}

void OcctViewer::pickHoverAgain(const QPointF& position) {
  if (m_view->Window().IsNull() || m_pointerOutside || !QRectF(rect()).contains(position) ||
      isCovered(position) || hoverHeldBack()) {
    return;
  }
  m_hoveredPoint.reset();
  ResetPreviousMoveTo();
  if (UpdateMousePosition(toDevicePixels(position), Aspect_VKeyMouse_NONE,
                          viewFlags(pressKeys(m_pointerModifiers)), false)) {
    m_hoverMoved = true;
    requestFrame();
  }
}

void OcctViewer::handleViewRedraw(const occ::handle<AIS_InteractiveContext>& context,
                                  const occ::handle<V3d_View>& view) {
  if (diagNoRedraw()) {
    // A diagnosis (MITCAD_DIAG_NO_REDRAW, mitcad#2874): OCCT is attached and
    // follows the view's size (paintView), but draws nothing; Qt's
    // framebuffer is cleared to grey as with MITCAD_DIAG_NO_VIEW_GL. OCCT
    // makes its own framebuffers only as it draws, so none are made.
    static bool told = false;
    if (!told) {
      told = true;
      qInfo().noquote() << QStringLiteral("3D view: attached, not drawn (MITCAD_DIAG_NO_REDRAW)");
    }
    if (QOpenGLContext* qt = this->context(); qt != nullptr && QOpenGLContext::currentContext() == qt) {
      QOpenGLFunctions* gl = qt->functions();
      gl->glBindFramebuffer(GL_FRAMEBUFFER, defaultFramebufferObject());
      gl->glDisable(GL_SCISSOR_TEST);
      gl->glColorMask(GL_TRUE, GL_TRUE, GL_TRUE, GL_TRUE);
      gl->glDepthMask(GL_TRUE);
      gl->glClearColor(0.5F, 0.5F, 0.5F, 1.0F);
      gl->glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    }
    return;
  }
  m_frameRedraw.began = frameClockNs(); // (mitcad#5714)
  // A rendered image of another camera or size, or one that a camera
  // animation is about to move, would show the bodies where they no longer
  // are: this frame draws them shaded (mitcad#214).
  if (showsRenderedImage()) {
    const QString why = !ViewAnimation()->IsStopped() ? QStringLiteral("animation") : renderedImageStale();
    if (!why.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Render image dropped: %1").arg(why);
      setRenderedImage(QImage());
    }
  }
  // Perspective with Orthographic Faces (mitcad#2473): the camera as moved
  // for this frame (an orbit, a zoom, a turn) in the projection its
  // direction gives, or a camera animation's ends.
  followFacesInView();
  // The camera has moved for this frame: the grid follows the zoom at once,
  // the cube's own perspective the direction (mitcad#774).
  updateGrid();
  // A zoom that changed the hidden edges' dashes on the screen enough lays
  // them again (mitcad#2661).
  updateHiddenEdgeDashes();
  // So does one that changed the sketch curves' dashes enough
  // (mitcad#3076); their batches take the new pieces (mitcad#5257).
  updateSketchDashes();
  syncSketchBatches();
  // The milling outline picks lifted toward the camera as it is now (AF3b P4).
  updateOutlinePickLift();
  updateCubeEye();
  // A flow's lines end where the cards over the view begin (mitcad#6074).
  clipFlowPictures(true);
  // The bodies drawn anew since the last frame name their faces and edges
  // for the frame's stencil passes (mitcad#5232).
  markBodyStencil();
  // Whether OCCT draws this frame in full, not only its immediate layers
  // over the scene it keeps.
  bool fullFrame = view->IsInvalidated();
  // The drawings over the view it draws itself (mitcad#2296): painted for
  // this frame's camera before OCCT draws it, so that they move with the
  // scene in the same frame.
  for (const QPointer<ViewPaintLayer>& layer : m_paintLayers) {
    if (layer) {
      layer->beforeFrame(view);
    }
  }
  // OCCT lets the textures of the pictures they replaced go only in full
  // frames, and a frame in which only a picture changed is an immediate one:
  // while Sketch Dimension's value followed the pointer, every picture's
  // texture stayed, gigabytes of graphics memory (mitcad#2437,
  // view/ReplacedPictures.hpp). Once enough wait, this frame is a full one.
  for (const QPointer<ViewPaintLayer>& layer : m_paintLayers) {
    if (!fullFrame && layer && layer->wantsFullFrame()) {
      view->Invalidate();
      fullFrame = true;
    }
  }
  stepSketchGlide(true); // its clock starts with its first frame (mitcad#4293)
  QElapsedTimer drawing;
  drawing.start();
  AIS_ViewController::handleViewRedraw(context, view);
  m_frameRedraw.ended = frameClockNs();
  m_frameWhole = fullFrame;
  if (fullFrame) {
    m_sceneFrameMs = drawing.elapsed(); // drawHighlightSlice (mitcad#5721)
  }
  stepSketchGlide(false); // its frames between the views counted, its end logged
  // What their texture upload and draw found in this frame (GL errors,
  // times; mitcad#2406): logged, and a failure turns them into widgets over
  // the view for the session.
  for (const QPointer<ViewPaintLayer>& layer : m_paintLayers) {
    if (layer) {
      layer->afterFrame();
    }
  }
  if (fullFrame) {
    for (const QPointer<ViewPaintLayer>& layer : m_paintLayers) {
      if (layer) {
        layer->fullFrameDrawn();
      }
    }
  }
  // A camera animation moved the camera as the frame was drawn: they are
  // painted for it in the next frame.
  for (const QPointer<ViewPaintLayer>& layer : m_paintLayers) {
    if (layer && layer->behindCamera(view)) {
      requestFrame();
      break;
    }
  }
  // A camera animation moved the camera as the frame was drawn, or ended in
  // another projection (Perspective with Orthographic Faces at a face): the
  // cube's perspective follows in the next one.
  if (updateCubeEye()) {
    requestFrame();
  }
  if (toAskNextFrame()) {
    requestFrame(); // keep animations such as the orientation cube running
  }
}

} // namespace mitcad
