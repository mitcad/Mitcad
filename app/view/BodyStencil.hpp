// SPDX-License-Identifier: MIT
#pragma once

#include <cstdint>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <AIS_InteractiveObject.hxx>
#include <Aspect_DisplayConnection.hxx>
#include <Bnd_Box.hxx>
#include <Graphic3d_CStructure.hxx>
#include <Graphic3d_Camera.hxx>
#include <Graphic3d_PolygonOffset.hxx>
#include <Graphic3d_StructureManager.hxx>
#include <Graphic3d_ZLayerId.hxx>
#include <NCollection_Vec3.hxx>
#include <OpenGl_GraphicDriver.hxx>
#include <OpenGl_Structure.hxx>
#include <OpenGl_StructureShadow.hxx>
#include <OpenGl_View.hxx>
#include <OpenGl_Workspace.hxx>
#include <Prs3d_Presentation.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <QString>
#include <SelectMgr_Selection.hxx>

#include "MotionRelief.hpp"
#include "ShadingEffects.hpp"

class OpenGl_Context;

namespace mitcad {

// A body's edges against the faces of the other bodies (mitcad#5232).
//
// A body's faces are drawn with OCCT's slope-scaled fill offset (factor 1),
// which pushes each face back by about a pixel's slope so that its own
// edges draw over it without stitching. Zoomed far out that offset is
// longer than a thin plate is thick, and the edges of a body behind the
// plate (a stiffener touching its back face) passed the depth test through
// it. The depth buffer alone cannot tell a face's own edge from another
// body's at the same depth, so each body writes its number into the stencil
// buffer where its faces are the nearest, and its edges are drawn twice.
// Nearest by the faces' own depth, not by the one with the offset
// (mitcad#7104, mitcad#7106): before anything else of their layer is drawn
// the depth buffer is copied aside and the bodies' faces are drawn with
// their colours and numbers and no slope offset (kCentreFactor), so that
// each sample has the colour and the number of the face in sight there.
// That depth is kept, the copied one put back, and the faces are drawn once
// more with their offset into the depth alone (drawLayerFaces): everything
// drawn after them, their own edges first, meets the depth it always met.
// The offset is each face's own: seen at a shallow
// angle a plate is pushed back further than a stiffener's side face turned
// more to the viewer, and by the depth with the offsets that face was the
// nearest in a narrow band along its top edge, 0.2 of a pixel tall at 10 mm
// per pixel along (-0.457, 0.785, -0.419) (the plate pushed back 21.7 mm
// and only 11.9 mm in front, the face 6.4 mm). The band had the
// stiffener's number, so its edges, and a selected face's boundary, were
// drawn there over the plate, and it had the side face's colour. The faces
// go first by the frame's own hand, not by a lower display priority: OCCT's
// picks compare the priorities too (SelectMgr_SortCriterion).
//
// 1. In their layer (the visible edges' layer), where the nearest face is
//    one of the body's own: against the faces' depth with the offset, as
//    before (a body's own edges never stitch on its faces).
// 2. After every body's first pass, by the frame's finish (an object of
//    its own, last in that layer): the depth buffer is copied aside, the
//    bodies' faces are drawn into the depth alone, nearer by a part
//    of a pixel's slope than without an offset (kOtherFactor, and the
//    smallest depth steps), the
//    edges are drawn where the nearest face is another body's (or none)
//    against that depth, and the copied depth is put back, so that
//    everything drawn later (sketches on the faces, highlights) meets the
//    faces' depth as before. Since mitcad#5450, where OCCT can test a line
//    at its centre (port patch 1840, OpenGl_ShaderManager::
//    SetLineFacesDepth), they are not drawn again here: the depth that
//    numbered the bodies (kCentreFactor, no slope offset) is kept in
//    a texture. The edges meet everything drawn
//    before them in the depth buffer, and the faces' depth through OCCT's test:
//    each sample of a line is compared with the faces' depth at its
//    projection on the line's centre, carried there from the sample along
//    the face's slope, and hidden where the line lies behind it by more
//    than the rounding of those depths (OCCT's shader takes that from the
//    depth buffer's step it is given: a step and a half, and half a step
//    more for each pixel the face's depth is carried). Where that test is
//    not available (OpenGL before 4.0, a texture of the depth's format or
//    OCCT's line program with the test that cannot be made), the edges
//    meet the faces with kOtherFactor in the depth buffer.
//
// A line one pixel wide is drawn at its own depth across its width, while
// the face behind or in front of it changes its depth across that width.
// How far depends on the renderer: with the line's depth taken across its
// width as the depth at its centre, up to half a pixel's slope; a renderer
// that interpolates a multisampled line's depth along its major axis alone
// keeps it along the minor axis, over half the width divided by the cosine
// of the line's angle to its major axis (0.58 of a pixel's slope for the
// isometric view's lines 30 degrees to the horizontal). The faces of this
// pass are therefore brought nearer by 0.3 of a pixel's slope: an edge of
// another body behind a face is hidden whole where it lies deeper than
// that reach less 0.3 behind it (0.28 of the slope for the isometric
// view's lines). At 10 mm per pixel the stiffener's edges 5 mm behind a
// plate turned 55 degrees to the view lie 8.7 mm behind it along the line
// of sight (a pixel's slope 14 mm, 0.61 of it). A tenth of the slope kept
// in this pass let one sample in four of those edges through with one
// renderer (0.92.0's release check, in perspective), a third of it their
// far side; with none (a margin of 0.03 of the slope, under half a
// millimetre, which the perspective depth's steps and the samples' places
// eat) one sample in four or five still showed through at some of the
// camera's sub-pixel places (0.93.0's release check and dev bundle checks,
// in perspective). An edge lying on another body's face (a body standing
// on a plate) keeps its half over its own faces (pass 1 keeps it whole)
// and, on the other side, nothing where the other face comes nearer and
// its part beyond 0.3 of a pixel where the face goes away: drawn a little
// thinner there with multisampling; without it, a pixel of a line one
// pixel wide whose centre falls on the side where the face comes nearer is
// left out, so the line can show gaps (mitcad#5393). So does an edge in front of another
// body's face by less than 0.3 of a pixel's slope.
//
// With the test at the line's centre (mitcad#5450) none of that applies: a
// sample is compared with the face at the same point of the line, so the
// edge on the plate is drawn across its whole width (the faces with no
// slope offset, kCentreFactor) while an edge behind the plate by more than
// the depths' rounding is hidden across its whole width. That rounding has
// to stay a few steps of the depth buffer: in perspective OCCT puts the
// near plane as close as 0.06 percent of the distance to the model's
// centre (Graphic3d_Camera::ZFitAll), where a step at the plate seen from
// 9.7 m is about 0.96 mm: the stiffener's edges 5 mm behind the plate (8.7
// mm along the line of sight) lie 9 steps behind it, 8 behind the faces'
// depth with kOtherUnits, and a tolerance of 8 steps let one sample in four
// of them through (mitcad#5450's first bundle check). The face's depth is
// carried from the sample to the line along its slope over the next two
// pixels away from the line; where a face's edge lies within them (the
// slope not even), along that axis it is not carried, and the sample meets
// the face at the sample.
//
// The numbers are 1 to 255, given in turn: two bodies with the same number
// (more than 255 bodies drawn) treat each other's faces as their own, as
// all bodies did before. OCCT draws every structure of the view through
// BodyStencilDriver's structures; only the bodies' faces and edges the view
// names (BodyStencilStructure::setRole) take part, and only in a full redraw
// of a BodyStencilView: a frame never lasts past it, so the structures it
// lists are never used after one is removed, and OCCT's redraws of the
// immediate layers alone (a hover) draw them as before. Without a stencil buffer
// the edges are drawn once, as before; where the depth cannot be copied,
// their second pass meets the faces with the offset, as before.
//
// A selected body's shadows (mitcad#5393, OcctViewer::drawHighlightShadows:
// OCCT shadows of its faces and edges in the selection's look). The shadow
// of its edges, drawn in their layer, takes part as those edges
// (BodyStencilShadow): with its body's number in both passes, so that it
// meets the other bodies' faces as the plain edges under it do. It is drawn
// after them in each pass: in the second one against the depth they wrote
// (not in front of it), so that it covers them there too. The shadow of
// its faces is a fill (Role::Fill, below): OCCT draws a shadow's triangles
// with their own groups' aspect, so they keep their body's fill offset (the
// highlight look sets only the colours) and lie at their body's faces'
// depth. A shadow in the top layer is a hover's (Role::Hover, below); one
// in another layer is drawn as OCCT draws it.
//
// Highlights drawn as objects of their own (mitcad#5399, OcctViewer::
// drawHighlight: a selected face's, feature's or edge's, a timeline hover's
// faces) are in the top layer, which is immediate: OCCT draws it over a
// copy of the frame's colour and depth, without its stencil
// (OpenGl_View::blitBuffers), also alone for a hover. Their faces are
// filled with their body's own fill offset less kHighlightLift of a
// pixel's slope (OcctViewer::drawHighlight), so that they lie just in
// front of their body's faces and are hidden where those are. A
// selection's fills (and a selected body's face shadows) are drawn by an
// object of their own in a layer that is not immediate, the last before
// the immediate ones, with the bodies' full frame (mitcad#5809,
// OcctViewer::m_selectionFillLayer): against the same depth, the frame's
// finish having put it back; a timeline hover's stay in the top layer. Their lines
// (an edge, the faces' boundaries) take part as Role::Highlight with their
// body's number: while any does, the frame's finish, after its second
// pass's edges, copies the depth and stencil buffer aside and draws the
// faces once more into that copy's depth alone, nearer by
// kHighlightReach of a pixel's slope for each pixel of the highlights'
// widest line beyond one (BodyStencilFrame::
// keepForHighlights). A line one pixel wide meets the faces as the plain
// edges do; a wider one (a selected edge 4 pixels wide) reaches its width's
// half over the cosine of its angle to its major axis from its centre, 2.3
// of a pixel's slope in the isometric view, and with the second pass's
// depth alone its far side showed through the plate at 10 mm per pixel
// (0.61 of the slope in front). A highlight's line lying on another body's
// face, or in front of it by less than that reach, keeps only its part
// over its own faces on that side: thinner there, never stitched. In each
// redraw of the
// immediate layers (one after a full redraw, or alone) the first highlight
// copies the numbers back into the stencil (beginHighlights): its lines
// are drawn where the number is their body's against the faces' depth
// with the offset, as before, and the highlights' finisher, last in the
// top layer, draws them where it is another body's or none against the
// kept depth, then puts the depth back (finishHighlights). A copy kept by
// an earlier full redraw than the view's last one (none kept then: a style
// without the frame, no stencil) is never used: the lines are drawn as
// before.
//
// Fills over a body's faces (mitcad#7104: a selection's in the fills'
// layer and a selected body's face shadows, Role::Fill, and a timeline
// hover's faces in sight, a Role::Highlight that fills). Their offset, near
// their body's faces', keeps them under the edges drawn over those faces,
// but it let them out in front of another body as it did the faces
// themselves. So they are drawn only where they are in sight by the faces'
// own depth, which every full frame keeps (keepOwnDepth). OCCT calls each
// structure in its pass of the opaque
// parts first, which lists the fills (noteFill), and draws them in its pass
// of the see-through parts, where the first one copies the kept depth into a
// framebuffer of the marks' own (m_marks), draws all those listed into its
// depth and stencil, kHighlightLift of a pixel's slope in front of their
// faces, each with a mark of its own (1 to 63 in turn, kFillMarks), and
// copies the marks into the view's stencil (markFills).
// Each fill is then drawn with its own offset as before, where its mark is.
// By that depth, not by the body's number: a face lying in the face of
// another body keeps its fill whichever of the two was drawn last.
// Both comparisons, the marks' and the fill's own, are of the same triangles
// drawn by two GLSL programs, a lit and a see-through one, a tenth of a
// pixel's slope and 4 depth steps apart: 5 to 6 steps where something shown
// reaches behind the eye and the near plane is as close as OCCT lets it be. So
// the two have to compute the same depth. The programs declare their position
// invariant (port patch 7905; before, a graphics driver could round it
// differently in each, and a fill had gaps in blocks of 16 x 16 pixels,
// mitcad#7905), and a fill is drawn from its body's own points with that
// body's placement (OcctViewer::facesAsDrawn).
//
// The view's own depth is never changed for the marks, nor for the
// highlights' kept depth above (mitcad#7913). Both were drawn into it and the
// depth from before copied back, and in a reported frame (four samples or
// more, driver unknown) a selected cylinder's fill was missing in every other
// square of 16 x 16 pixels, on a grid of the graphics card's, in one part of
// the face: not the facets' shape. A curve on the face, drawn before those
// copies, and the selected rim, drawn after a copy of the stencil alone, were
// whole over the same squares. A depth left there from either drawing lies in
// front of the fill, whose own offset is nearly the faces', and hides it. That
// is read from the picture and this code: no renderer of the tests drew it.
//
// The view's depth put back (mitcad#8086, view/ViewportDepth.hpp). The faces
// drawn at their own depth and the second pass's edges leave a depth that the
// rest of the frame must not meet, so the one copied aside before each comes
// back. That is a blit into the framebuffer that is drawn on, and with NVIDIA's
// driver 470 a reported view had dark blocks over an unselected body, with
// samples and without. With that driver the depth is drawn back instead: the
// copies are textures, and a triangle over the view writes each sample's depth
// from them (drawDepth). The same goes for the depth of the marks and of the
// highlights, which are drawn on too. The stencil has no such way: the bodies'
// numbers for highlights and hovers, and the fills' marks, are still copied.
//
// The hovers in the immediate layers (mitcad#7106, Role::Hover: the view's
// own, OCCT's shadows in the top layer; the Browser's in sight, shadows
// there too; a hovered chain; the edges in sight of the revealed body; the
// mark of a hovered plane) start without a full frame, so nothing can be
// drawn for them when they do: they take what every full frame keeps, its
// faces' own depth with the bodies' numbers. Where the test at the lines'
// centre is there that is the texture it reads anyway (copyFacesDepth), no
// copy more than before; elsewhere one copy more (m_own). Their see-through
// faces are fills as above. Their lines are drawn where the number is
// their body's against the faces' depth with the offset, as before (their
// own faces' facets never cut a curved edge), and where it is another
// body's or none against that depth and, by the test at their centre, the
// faces' own depth (drawHoverLines): a hovered edge 12 mm behind a plate
// pushed back 22 mm was drawn over it in its whole width. A plane, a sketch's
// curve or region and an axis are on no body (number 0): their lines meet
// every body by that test, with more depth steps allowed (kPlaneSteps), as a
// plane may be drawn by a transformation of its own (its size kept on the
// screen) and so rounded apart from a face it lies in, and with the reach
// their own lines have (freeReach, below). Without the test at the lines' centre the lines are drawn as
// before. The view's own hover and a hover drawn as an object may lie in
// one place, one blended over the other (a hovered plane and its mark), so
// each has a bit of its own beside the fills' marks (kShadowHoverMark,
// kObjectHoverMark), written without hiding what lies behind it. In a
// stereo picture nothing kept is used: the frame draws two eyes, and what
// it keeps is one eye's.
//
// What lies on no body (mitcad#7107, Role::Free): the sketches' curves and
// regions, planes and axes, the previews' tools, a drag's stand-in, and the
// highlights of these; a sketch and what is drawn on it alike. They too met
// the faces' depth with the offset, a region pulled another slope nearer:
// one 5 mm behind a plate's face, 11.9 mm along the view above, lay 31 mm in
// front of the plate's depth there. How near to a body's face, by the faces'
// own depth, they may lie behind it and still show:
// - a flat fill: what a fill over a body's faces may, kHighlightLift of a
//   pixel's slope and a few depth steps. On a face it lies in that face's
//   plane, so that is rounding only.
// - a preview's curved faces besides: as far as two meshes of one surface
//   lie apart, meshDeviation() mm along the surface's normal
//   (BodyStencilFrame::allowance). A cut's tool shares the hole's wall with
//   the body but not its triangles, and with the rounding alone its fill came
//   out in patches there. So do the regions of a sketch on a cylinder's, a
//   cone's or a bore's wall, their highlights and hovers: they are laid onto
//   the face as triangles of their own (sketch::wrappedFace).
// - a line: kPlaneSteps, and kLineReach times the bodies' mesh deviation
//   along the line of sight, as a curve on a round face lies off its facets.
// - a point's marker (mitcad#7897): what a line is, at the marker's centre. It
//   has one depth across its whole size, so it is tested once and drawn whole
//   or not at all (OCCT's point program does it in its vertex stage, port patch
//   1840). At an edge of a face the deepest of the faces that meet the centre's
//   pixel counts, so that a marker on the edge shows. One in sight is brought
//   in front of the faces under it: with its centre's depth, a marker on a
//   slanting face lost the half over which the face comes nearer. It so covers
//   the edge of a body beside it, and what else is in the depth buffer still
//   hides it.
// Both in millimetres of the model, not in pixels: zoomed out they do not
// grow, as the offset does. A line's and a marker's are taken at its own
// distance from the eye (W-352). The depth with the offset still hides them too.
//
// Their lines and markers are drawn once, by the test at their centre
// (drawFreeLines); so are those of their hovers. Their fills lie under and
// over other fills and are all blended, so the fills' marks, of which the
// last drawn wins, do not fit:
// each group has a bit of the stencil, and those in one plane or on one round
// face (a sketch's regions, their highlights) are one group, as where one is
// in sight the others are. Eight groups fit in the stencil at a time
// (kFreeGroups): the marks are written in rounds, one for the bodies' fills
// and one for each eight groups, when the first fill of another round draws.

class BodyStencilFrame;
class BodyStencilStructure;

// A structure that takes part in the frame: a body's faces or edges, or
// the shadow of its edges.
class BodyStencilPart {
public:
  // Faces and Edges: a body's, in a full redraw. Highlight: a highlight's
  // lines on a body, in the immediate layers (mitcad#5399). Fill: a
  // see-through fill over a body's faces, without lines (mitcad#7104).
  // Hover: a hover's faces and lines in the immediate layers, on the body
  // of its number, or a plane's on none (0; mitcad#7106). HiddenEdges: a
  // body's edges behind faces, drawn as OCCT draws them, or not at all in a
  // frame without edges (mitcad#7385). Free: on no body, its see-through
  // faces and its lines (mitcad#7107).
  enum class Role { None, Faces, Edges, Highlight, Fill, Hover, HiddenEdges, Free };

  BodyStencilPart() = default;
  BodyStencilPart(const BodyStencilPart&) = delete;
  BodyStencilPart& operator=(const BodyStencilPart&) = delete;
  virtual ~BodyStencilPart() = default;

  // Its role now, its body's number and the polygon offset its own faces'
  // aspect has (a body's faces', a fill's).
  virtual Role role() const = 0;
  virtual std::uint8_t id() const = 0;
  virtual const Graphic3d_PolygonOffset& facesOffset() const = 0;
  // Whether it is drawn over its body's own edges at their depth (a
  // selection's shadow of them): its second pass then passes at the depth
  // they wrote.
  virtual bool coversEdges() const { return false; }
  // Whether it draws see-through faces over its body's (mitcad#7104): a
  // fill, or a highlight with its faces filled in the immediate layers.
  virtual bool fillsFaces() const { return role() == Role::Fill || role() == Role::Hover; }
  // The bit of the stencil its fill's mark has to itself, as another fill
  // may lie in its place (a hover's, BodyStencilFrame::kShadowHoverMark);
  // 0: a number among the fills' marks.
  virtual std::uint8_t ownMark() const { return 0; }
  // What lies on no body (mitcad#7107): the group its fill is marked with (0:
  // none, a fill of the bodies'), how far its curved faces' mesh may lie from
  // a body's of the same surface (mm), and its box's nearest point to the eye
  // along the view (the camera's distance without a box).
  virtual int freeGroup() const { return 0; }
  virtual double meshDeviation() const { return 0.0; }
  virtual double nearestTo(const Graphic3d_Camera& camera) const;
  // Drawn as OCCT draws it, for the frame's second pass.
  virtual void renderPlain(const occ::handle<OpenGl_Workspace>& workspace) const = 0;

  // The frame serial it was last noted in (BodyStencilFrame::drawn).
  mutable unsigned int noted = 0;
  // The redraw of the immediate layers it was last noted in
  // (BodyStencilFrame::drawnHighlight).
  mutable unsigned int notedHighlight = 0;
  // The redraw its fill was last listed in, and its mark in the stencil
  // there (BodyStencilFrame::noteFill, markFills).
  mutable unsigned int notedFill = 0;
  mutable std::uint8_t fillMark = 0;
  mutable std::uint8_t fillMask = 0xFF; // the bits it is in
  mutable unsigned int fillRound = 0;   // the round its mark is written in

protected:
  // Its first pass in `frame` (structure: the OCCT structure it is), or as
  // OCCT draws it outside one.
  void renderInFrame(const Graphic3d_CStructure& structure, BodyStencilFrame* frame,
                     const occ::handle<OpenGl_Workspace>& workspace) const;
};

// One view's frame: the bodies' structures drawn in it, the depth copy.
class BodyStencilFrame {
public:
  BodyStencilFrame() = default;
  BodyStencilFrame(const BodyStencilFrame&) = delete;
  BodyStencilFrame& operator=(const BodyStencilFrame&) = delete;

  // The part of a pixel's slope the faces keep in the second pass (less
  // than none: nearer by 0.3 of it, as a line's depth across its width may
  // differ from the face's by 0.58 of the slope and more, see above), and
  // the smallest depth steps (contact without flicker).
  static constexpr float kOtherFactor = -0.3f;
  static constexpr float kOtherUnits = 1.0f;
  // The part of a pixel's slope the faces keep where the bodies are numbered
  // by it (mitcad#7104) and in the second pass with the test at the lines'
  // centre (mitcad#5450, see above): none, as that test compares a line with
  // the face at its centre; brought nearer, they hid the edges lying on them.
  static constexpr float kCentreFactor = 0.0f;
  // The bits of the stencil the fills' marks take, and those of the view's
  // own hover and of a hover drawn as an object (markFills).
  static constexpr std::uint8_t kFillMarks = 0x3F;
  static constexpr std::uint8_t kShadowHoverMark = 0x80;
  static constexpr std::uint8_t kObjectHoverMark = 0x40;
  // How far in front of its body's faces a highlight's faces are filled
  // (mitcad#5399): this part of a pixel's slope less than their fill
  // offset's factor, and these depth steps less than its units.
  static constexpr float kHighlightLift = 0.1f;
  static constexpr float kHighlightUnits = 4.0f;
  // How much nearer the faces are in the depth kept for the highlights'
  // lines (mitcad#5399): this part of a pixel's slope for each pixel of
  // their widest line beyond one (half of it on each side, over the cosine
  // of 45 degrees, the steepest a line's minor axis lies to it), so that a
  // wide line meets the other bodies' faces as a plain edge one pixel wide
  // does: a selected edge 4 pixels wide reaches 2.3 of a pixel's slope from
  // its centre in the isometric view, 2.4 of it is taken off (2.1, and
  // kOtherFactor's 0.3).
  static constexpr float kHighlightReach = 0.71f;
  // The depth steps the lines of what lies on no body are allowed behind a
  // face for each one a body's edge is (mitcad#7106, see above): six in all,
  // besides freeReach.
  static constexpr float kPlaneSteps = 4.0f;
  // What lies on no body (mitcad#7107): the groups marked in one round, a bit
  // of the stencil each; the most a body's display mesh lies from its faces
  // (mm, DisplayMeshes' largest deviation), and how many times that a line may
  // lie behind them along the line of sight (a face turned up to 70 degrees
  // away).
  static constexpr unsigned int kFreeGroups = 8;
  static constexpr double kBodyMeshDeviation = 0.5;
  static constexpr double kLineReach = 3.0;
  // The polygon offset's factor of that pass for lines `lineWidth` device
  // pixels wide: kOtherFactor less kHighlightReach for each pixel beyond
  // one.
  static float highlightFactor(float lineWidth);

  // What the redraws under way draw of the bodies (mitcad#7385,
  // view/MotionRelief.hpp), set by the view around each frame. In a lighter
  // one the frame stays closed: each body's faces and edges are drawn once
  // as OCCT draws them (the edges against the faces with their offset, as
  // without a stencil buffer), without the depth copies, or its edges are
  // left out; what a selection draws over them stays.
  void setMotionLook(MotionLook look) { m_motionLook = look; }
  MotionLook motionLook() const { return m_motionLook; }
  // The bodies whose faces the view's last full redraw drew, and the passes
  // of bodies' faces and edges it took.
  int bodiesDrawn() const { return m_bodiesDrawn; }
  int bodyDraws() const { return m_bodyDraws; }
  // A body's part drawn outside the open frame.
  void countPlain(bool faces) {
    ++m_bodyDraws;
    m_bodiesDrawn += faces ? 1 : 0;
  }

  // Ground shadows and Ambient occlusion of this view (mitcad#8209).
  ShadingEffects& effects() { return m_effects; }

  // Before a structure of `layer` draws in a full redraw's pass of the
  // opaque parts: at the first one of a layer that holds bodies' faces,
  // opens the frame (clears the stencil) and draws those faces (see above),
  // each with its number. Whether it held any (the frame is then open for
  // the rest of the redraw; a body in another layer draws in its turn, as
  // before mitcad#7104).
  bool drawLayerFaces(const occ::handle<OpenGl_Workspace>& workspace, Graphic3d_ZLayerId layer);
  // Whether the frame is open and takes structures: false outside a full
  // redraw (OCCT's redraw of the immediate layers alone, a hover), after
  // the frame's finish (the immediate layers of a full redraw) and when the
  // framebuffer has no stencil: drawn as before.
  bool isOpen() const;
  // Whether the frame drew this body's faces already (drawLayerFaces).
  bool hasDrawn(const BodyStencilPart* faces) const { return isOpen() && faces->noted == m_serial; }
  // A body's structure (or the shadow of its edges) drawn in this frame's
  // first pass.
  void drawn(const BodyStencilPart* part, bool edges);
  // The second pass (the finisher's element), closing the frame. Only for
  // the frame of the full redraw under way: the structures listed are
  // never used after the redraw that drew them (a structure removed since
  // is gone).
  void finish(const occ::handle<OpenGl_Workspace>& workspace);
  // The depth copies' framebuffers let go (the finishers' resources).
  void release(OpenGl_Context* context);

  // Highlights drawn as objects of their own (mitcad#5399). Whether the
  // finish keeps a depth of the faces and the bodies' numbers for them
  // (set by the view while a highlight takes part; a change shows from the
  // next full redraw), and the widest line they draw in device pixels.
  void keepForHighlights(bool keep, float lineWidth);
  // Called by a highlight's structure before it draws in the immediate
  // layers: opens their pass (the kept numbers copied back into the
  // stencil) at the first one of a redraw (BodyStencilView::pass). False
  // when nothing is kept from the view's last full redraw, in OCCT's pass
  // of the see-through parts and when a copy fails: drawn as before.
  bool beginHighlights(const occ::handle<OpenGl_Workspace>& workspace);
  // A highlight's structure drawn in this pass where its body is the
  // nearest.
  void drawnHighlight(const BodyStencilPart* part);
  // Their second pass (the highlights' finisher, last in the top layer):
  // where another body's face is the nearest or none, against the kept
  // depth; the depth put back after.
  void finishHighlights(const occ::handle<OpenGl_Workspace>& workspace);

  // Fills over the bodies' faces (mitcad#7104): none takes part now, so that
  // how they meet the other bodies is logged again when one next does.
  void endFills() { m_notedFills.clear(); }
  // A fill's structure in OCCT's pass of the opaque parts: listed for the
  // pass of the see-through ones that follows.
  void noteFill(const BodyStencilPart* part);
  // Before a listed fill draws in the pass of the see-through parts: whether
  // the fills' marks are in the stencil (written at the first one). False
  // when no depth is kept from the view's last full redraw or a copy fails:
  // drawn as before.
  bool fillsMarked(const occ::handle<OpenGl_Workspace>& workspace, const BodyStencilPart* part);

  // The hovers (mitcad#7106). What the view's own hover is on, set by the
  // view before each frame: nothing that takes part, a body (its number) or
  // a plane (0). OCCT makes the hover's shadows itself, so they ask here.
  void setHovered(std::optional<std::uint8_t> id) { m_hovered = id; }
  const std::optional<std::uint8_t>& hovered() const { return m_hovered; }
  // Another hover than before: how it meets the other bodies is logged
  // anew.
  void newHover();
  // The layer of the sketches' points, after the top one: a shadow in it is a
  // hover of one (mitcad#7897).
  void setPointLayer(Graphic3d_ZLayerId layer) { m_pointLayer = layer; }
  Graphic3d_ZLayerId pointLayer() const { return m_pointLayer; }
  // A hover's lines, in the pass of the opaque parts of the immediate
  // layers. False when they cannot be drawn by the faces' own depth
  // (nothing kept from the view's last full redraw, no test at the lines'
  // centre): draw them as before.
  bool drawHoverLines(const occ::handle<OpenGl_Workspace>& workspace, const BodyStencilPart* part);

  // The lines and the points' markers of what lies on no body (mitcad#7107,
  // mitcad#7897), in the pass of the opaque parts, against the depth buffer
  // and the faces' own depth at their centre. False when that cannot be
  // tested: draw them as before.
  bool drawFreeLines(const occ::handle<OpenGl_Workspace>& workspace, const BodyStencilPart* part);

private:
  // A copy of the drawn framebuffer's depth (and stencil): a framebuffer
  // with one renderbuffer of its depth format and samples.
  struct DepthCopy {
    unsigned int framebuffer = 0;
    unsigned int renderbuffer = 0;
    // In the renderbuffer's place where the depth is drawn back (mitcad#8086),
    // and the target it is bound to.
    unsigned int texture = 0;
    unsigned int target = 0;
    int width = 0; // 0: holds nothing
    int height = 0;
    int samples = -1;
    unsigned int format = 0;
    // The format a copy failed in: not tried again until the framebuffer's
    // format changes.
    unsigned int failedFormat = 0;
  };
  // The drawn framebuffer's depth (`bits`: depth, stencil or both) into
  // `copy`, or back from it. False when it cannot be, `why` saying why.
  bool copyDepth(const occ::handle<OpenGl_Context>& gl, DepthCopy& copy, bool back, unsigned int bits,
                 QString& why);
  static void releaseCopy(OpenGl_Context* context, DepthCopy& copy);
  // `copy`'s framebuffer and renderbuffer of this format (`stencil`: depth
  // and stencil in one), samples and size, made anew when they differ; false
  // when they cannot be.
  bool makeCopy(const occ::handle<OpenGl_Context>& gl, DepthCopy& copy, unsigned int format, bool stencil, int samples,
                int width, int height, QString& why);
  // `bits` of the view's pixels from one framebuffer into another of the same
  // format and samples; false on an OpenGL error.
  static bool blitCopy(const occ::handle<OpenGl_Context>& gl, unsigned int from, unsigned int to, unsigned int bits);
  // Whether the depth is put back by drawing it and not by a blit
  // (mitcad#8086, viewportDepth), asked of the driver once a context.
  bool drawsDepthBack(const occ::handle<OpenGl_Context>& gl);
  // The depth in `texture` (`samples` of it) into the drawn framebuffer's, at
  // the view's pixels, whatever is there; the stencil and the colours stay.
  // False where the driver could not: blit it.
  bool drawDepth(const occ::handle<OpenGl_Context>& gl, unsigned int texture, int samples);
  // The bodies' faces, with `factor` of a pixel's slope and kOtherUnits
  // depth steps, or (no factor) with their own offset, into the depth alone;
  // with `seen` their colours and their bodies' numbers into the stencil
  // too. Leaves the depth test at LEQUAL with depth writes on.
  void drawFaces(const occ::handle<OpenGl_Workspace>& workspace, std::optional<float> factor, bool seen);
  // The faces' own depth, in the depth buffer now, and the bodies' numbers
  // kept for the rest of this frame and for the redraws of the immediate
  // layers alone that follow it: in the texture for the test at the lines'
  // centre where it can be, else in a copy.
  void keepOwnDepth(const occ::handle<OpenGl_Workspace>& workspace);
  // Whether it is there for this redraw (`why` not): kept by the view's last
  // full redraw, the frame under these layers.
  bool ownDepthKept(const occ::handle<OpenGl_Workspace>& workspace, QString& why) const;
  // The bodies' numbers kept in the texture into the drawn framebuffer's
  // stencil.
  bool putOwnNumbers(const occ::handle<OpenGl_Context>& gl, QString& why);
  // The depth that was kept into the marks' framebuffer (m_marks), made as
  // the drawn one.
  bool ownDepthForMarks(const occ::handle<OpenGl_Context>& gl, QString& why);
  // Whether what was kept has the drawn frame's size (`why` not).
  bool ownDepthFits(const occ::handle<OpenGl_Context>& gl, QString& why) const;
  // `mm` of the model along a face's normal at `part`, as a polygon offset
  // takes it: at a slope of k, mm * sqrt(1 + k * k) along the line of sight
  // is at most mm and k * mm, a part of a pixel's slope.
  struct Allowance {
    float factor = 0.0f; // of a pixel's slope
    float steps = 0.0f;  // of the depth buffer
  };
  Allowance allowance(const occ::handle<OpenGl_Workspace>& workspace, const BodyStencilPart& part, double mm) const;
  // How far a line or a marker on no body may lie behind a face besides the
  // rounding, kLineReach times the bodies' mesh deviation along the view, as
  // OCCT's test takes it (OpenGl_ShaderManager::SetLineFacesDepth): the
  // shader works out the window depth of these millimetres where the line or
  // the marker is. In perspective they are the more depth the nearer to the
  // eye, so that no one number does for a sketch: taken where it is nearest,
  // or passes the eye, every point of it showed through the bodies (W-352).
  static NCollection_Vec3<float> freeReach(const Graphic3d_Camera& camera);
  // Each listed fill's round and mark, and a round's marks into the stencil
  // (see above).
  void giveMarks();
  bool markFills(const occ::handle<OpenGl_Workspace>& workspace, unsigned int round);
  void noteFills(const QString& state);
  void noteFreeLines(const QString& state);
  void noteFaces(const QString& state);
  void noteHoverLines(const QString& state);
  // Whether the second pass can test its edges at their centre
  // (mitcad#5450): OCCT can, and neither the texture nor the line program
  // failed before in the depth copy's format.
  bool canTestAtCentre(const occ::handle<OpenGl_Context>& gl) const;
  // The faces' depth (drawn with kCentreFactor) and the bodies' numbers
  // copied into the texture that the edges of the second pass are tested
  // against at their centre; false where it could not be (the texture takes
  // m_depth's format, samples and size).
  bool copyFacesDepth(const occ::handle<OpenGl_Context>& gl);
  // The lines drawn next with OCCT's test of a line against that texture at
  // its centre (on; `steps` depth steps for each one its rounding allows;
  // with `points` the points' markers too, each at its own; `reach`: how far
  // behind the faces besides, freeReach) or without it again (off). False
  // when it could not be turned on (OCCT's line program with the test not
  // made).
  bool testAtCentre(const occ::handle<OpenGl_Context>& gl, bool on, float steps = 1.0f, bool points = false,
                    const NCollection_Vec3<float>& reach = NCollection_Vec3<float>(0.0f));
  // How lines and markers on no body met the bodies with that test, for the
  // log.
  QString freeLinesTested() const;
  void releaseCentre(OpenGl_Context* context);
  // The faces' own depth, in the depth buffer now, a sample a pixel, in a
  // texture (mitcad#8209); 0 where the driver cannot copy it.
  unsigned int seenDepth(const occ::handle<OpenGl_Context>& gl);
  // Ambient occlusion over the faces just drawn at that depth.
  void drawOcclusion(const occ::handle<OpenGl_Workspace>& workspace);
  void note(const QString& state);
  void noteHighlights(const QString& state);

  MotionLook m_motionLook = MotionLook::Full;
  // The full redraw counted, its counts, and whether it was a lighter one
  // (mitcad#7385): the immediate layers over it then find no depth kept,
  // which is not logged.
  unsigned int m_countedRedraw = 0;
  int m_bodiesDrawn = 0;
  int m_bodyDraws = 0;
  bool m_lighter = false;
  bool m_open = false;
  bool m_usable = false;
  // The full redraw (BodyStencilView::fullRedraw) the frame was opened in.
  unsigned int m_serial = 0;
  // The full redraw whose layers were looked through for faces, and the
  // last of them (drawLayerFaces).
  unsigned int m_lookedRedraw = 0;
  Graphic3d_ZLayerId m_lookedLayer = Graphic3d_ZLayerId_UNKNOWN;
  std::vector<const BodyStencilPart*> m_faces;
  std::vector<const BodyStencilPart*> m_edges;
  // The depth under the faces while they are drawn at their own depth, and
  // theirs with the offset while the second pass draws.
  DepthCopy m_depth;
  // Whether the depth could be copied before the faces, which were then
  // drawn at their own depth (or why not), and whether the texture for the
  // test at the lines' centre holds that one.
  bool m_copied = false;
  QString m_copyWhy;
  bool m_centreHeld = false;
  QString m_noted;
  // Whether a selection's shadow of edges took part, as last logged.
  bool m_notedCovers = false;
  // The faces' depth for the test at the lines' centre (mitcad#5450): a
  // framebuffer with one depth texture (multisample with the drawn
  // framebuffer's samples), its size, samples, format and target, and the
  // format it could not be made with (not tried again until it changes).
  unsigned int m_centre = 0;
  unsigned int m_centreDepth = 0;
  int m_centreWidth = 0;
  int m_centreHeight = 0;
  int m_centreSamples = -1;
  unsigned int m_centreFormat = 0;
  unsigned int m_centreTarget = 0;
  unsigned int m_centreFailedFormat = 0;
  // The texture bound before on the test's unit, put back after it.
  int m_centreUnitBefore = 0;
  // Whether OCCT could not make its line program with the test (not tried
  // again).
  bool m_centreProgramFailed = false;
  // The same of its point program (mitcad#7897).
  bool m_pointProgramFailed = false;
  // Whether the second pass's edges were tested at their centre, as last
  // logged.
  bool m_notedCentre = false;
  // For the highlights (mitcad#5399): whether wanted and their widest line,
  // the faces' depth for them with the bodies' numbers, the full redraw and
  // the view it was kept in (serial 0: none), the depth of their own pass
  // while their second pass draws, and their pass under way.
  bool m_keepWanted = false;
  float m_keptLineWidth = 1.0f;
  DepthCopy m_kept;
  unsigned int m_keptSerial = 0;
  const void* m_keptView = nullptr;
  DepthCopy m_highlightDepth;
  unsigned int m_highlightPass = 0;
  bool m_highlightOpen = false;
  bool m_highlightUsable = false;
  std::vector<const BodyStencilPart*> m_highlights;
  QString m_notedHighlights;
  // The faces' own depth kept with the bodies' numbers (mitcad#7104,
  // mitcad#7106): in the texture for the test at the lines' centre, or in
  // m_own, and the full redraw and the view it was kept in (serial 0:
  // none). The fills listed in the redraw under way, and whether their marks
  // were tried and are written, and those of which round. The marks are drawn
  // in a framebuffer of their own, m_marks (mitcad#7913).
  bool m_ownInTexture = false;
  DepthCopy m_own;
  unsigned int m_ownSerial = 0;
  const void* m_ownView = nullptr;
  std::vector<const BodyStencilPart*> m_fills;
  unsigned int m_fillPass = 0;
  bool m_fillsTried = false;
  bool m_fillsMarked = false;
  std::optional<unsigned int> m_fillRound;
  DepthCopy m_marks;
  // The faces' own depth without samples, and what it is for (mitcad#8209).
  DepthCopy m_seen;
  ShadingEffects m_effects;
  // The depth drawn back (mitcad#8086): whether it is, unset until a context
  // was asked, and the programs that draw it, without samples and with them
  // (`texture`: their sampler's place).
  struct DepthProgram {
    unsigned int program = 0;
    int texture = -1;
    bool failed = false;
  };
  std::optional<bool> m_drawsDepthBack;
  DepthProgram m_depthPrograms[2];
  QString m_notedFills;
  QString m_notedFaces;
  // The hovers (mitcad#7106): what the view's own is on, the redraw whose
  // stencil has the bodies' numbers for their lines (tried once, and whether
  // they are there), and the last lines logged of their faces and lines.
  std::optional<std::uint8_t> m_hovered;
  Graphic3d_ZLayerId m_pointLayer = Graphic3d_ZLayerId_UNKNOWN;
  unsigned int m_hoverPass = 0;
  bool m_hoverNumbered = false;
  QString m_notedHoverFills;
  QString m_notedHoverLines;
  // What lies on no body, as last logged (mitcad#7107).
  QString m_notedFreeFills;
  QString m_notedFreeLines;
};

// An OCCT structure that a body's faces or edges can take part in the frame
// as.
class BodyStencilStructure : public OpenGl_Structure, public BodyStencilPart {
  DEFINE_STANDARD_RTTI_INLINE(BodyStencilStructure, OpenGl_Structure)
public:
  explicit BodyStencilStructure(const occ::handle<Graphic3d_StructureManager>& manager)
      : OpenGl_Structure(manager) {}

  // A body's faces or edges with its number (1 to 255), `facesOffset` the
  // polygon offset its faces' aspect has (a highlight's or a fill's: its
  // own faces'); Role::None takes it out. `fillsFaces`: a highlight that
  // fills its faces too (mitcad#7104).
  void setRole(Role role, std::uint8_t id, const Graphic3d_PolygonOffset& facesOffset,
               const std::shared_ptr<BodyStencilFrame>& frame, bool fillsFaces = false);
  // On no body (Role::Free, mitcad#7107): `group` 1 and up, the same for the
  // fills of one sketch or plane, 0 for lines alone; `meshDeviation` that of
  // its curved faces (mm).
  void setFree(int group, double meshDeviation, const std::shared_ptr<BodyStencilFrame>& frame);
  Role role() const override { return m_role; }
  std::uint8_t id() const override { return m_id; }
  const Graphic3d_PolygonOffset& facesOffset() const override;
  int freeGroup() const override { return m_role == Role::Free ? m_group : 0; }
  double meshDeviation() const override { return m_role == Role::Free ? m_meshDeviation : 0.0; }
  double nearestTo(const Graphic3d_Camera& camera) const override;
  // A highlight's lines are drawn over their body's edges (mitcad#5399).
  bool coversEdges() const override { return m_role == Role::Highlight; }
  bool fillsFaces() const override {
    return m_role == Role::Fill || m_role == Role::Hover || (m_role == Role::Highlight && m_fillsFaces) ||
           (m_role == Role::Free && m_group != 0);
  }
  std::uint8_t ownMark() const override {
    return m_role == Role::Hover ? BodyStencilFrame::kObjectHoverMark : std::uint8_t{0};
  }
  // The frame it takes part in, none without a role.
  BodyStencilFrame* frame() const { return m_frame.get(); }
  // Whether it draws a body of the design, which casts a ground shadow
  // (mitcad#8209), whatever its role.
  void setCastsShadow(bool casts) { m_castsShadow = casts; }
  bool castsShadow() const { return m_castsShadow; }

  void Render(const occ::handle<OpenGl_Workspace>& workspace) const override;
  void renderPlain(const occ::handle<OpenGl_Workspace>& workspace) const override {
    OpenGl_Structure::Render(workspace);
  }
  // A shadow of it (Prs3d_PresentationShadow, a selection's or a hover's
  // look) as a BodyStencilShadow.
  occ::handle<Graphic3d_CStructure> ShadowLink(const occ::handle<Graphic3d_StructureManager>& manager) const override;

private:
  Role m_role = Role::None;
  std::uint8_t m_id = 0;
  // That of Role::Free is read from its own groups when asked.
  mutable Graphic3d_PolygonOffset m_facesOffset;
  bool m_fillsFaces = false;
  int m_group = 0;
  double m_meshDeviation = 0.0;
  bool m_castsShadow = false;
  std::shared_ptr<BodyStencilFrame> m_frame;
};

// OCCT's shadow of a structure (mitcad#5393): drawn in its body's
// edges' layer, the shadow of those edges (a selection's) takes part in the
// frame as them, with their number, drawn over them; one of its faces that
// is a selection's fill (setFill, mitcad#7104) as a fill; one in the top
// layer, of a body (the Browser's hover) or of what the view's own hover
// makes of the item under the pointer, as a hover (mitcad#7106), and so is one
// in the sketch points' layer (mitcad#7897); any other shadow (in another
// layer) is drawn as OCCT draws it.
class BodyStencilShadow : public OpenGl_StructureShadow, public BodyStencilPart {
  DEFINE_STANDARD_RTTI_INLINE(BodyStencilShadow, OpenGl_StructureShadow)
public:
  BodyStencilShadow(const occ::handle<Graphic3d_StructureManager>& manager,
                    const occ::handle<BodyStencilStructure>& body)
      : OpenGl_StructureShadow(manager, body), m_body(body) {}

  // A selection's fill over its body's faces.
  void setFill(bool fill) { m_fill = fill; }

  Role role() const override;
  std::uint8_t id() const override;
  const Graphic3d_PolygonOffset& facesOffset() const override;
  double nearestTo(const Graphic3d_Camera& camera) const override { return m_body->nearestTo(camera); }
  // A hovered region's on a round face, as the region's own (mitcad#7107).
  double meshDeviation() const override { return m_body->meshDeviation(); }
  bool coversEdges() const override { return true; }
  // The Browser's hover is of whole bodies, which hide one another.
  std::uint8_t ownMark() const override {
    return role() == Role::Hover && !ofBody() ? BodyStencilFrame::kShadowHoverMark : std::uint8_t{0};
  }

  void Render(const occ::handle<OpenGl_Workspace>& workspace) const override;
  void renderPlain(const occ::handle<OpenGl_Workspace>& workspace) const override {
    OpenGl_StructureShadow::Render(workspace);
  }

private:
  // Whether it is the shadow of a body's own faces or edges.
  bool ofBody() const { return m_body->role() == Role::Faces || m_body->role() == Role::Edges; }

  occ::handle<BodyStencilStructure> m_body;
  bool m_fill = false;
  // The offset of a hovered item's own faces, read when asked.
  mutable Graphic3d_PolygonOffset m_ownOffset;
};

// OCCT's view that marks its full redraws: a frame opens and finishes only
// inside one, so that a frame never outlives the redraw that drew it (OCCT
// redraws the immediate layers alone, without the finisher, for a hover).
class BodyStencilView : public OpenGl_View {
  DEFINE_STANDARD_RTTI_INLINE(BodyStencilView, OpenGl_View)
public:
  BodyStencilView(const occ::handle<Graphic3d_StructureManager>& manager,
                  const occ::handle<OpenGl_GraphicDriver>& driver, const occ::handle<OpenGl_Caps>& caps,
                  OpenGl_StateCounter* counter)
      : OpenGl_View(manager, driver, caps, counter) {}

  void Redraw() override;
  void RedrawImmediate() override;

  // The bodies' frame of this view, and that of the view being drawn (null
  // outside a redraw).
  void setBodyFrame(const std::shared_ptr<BodyStencilFrame>& frame) { m_bodyFrame = frame; }
  static BodyStencilFrame* drawnFrame();

  // The boxes of what is shown in groups that no view can show together
  // (mitcad#7093, view/FarGroups.hpp); fewer than two: the depth range is
  // OCCT's.
  void setGroups(std::vector<Bnd_Box> groups) { m_groups = std::move(groups); }
  // What the camera's depth range reaches, asked at every redraw: the group
  // the camera looks at while no other one is in sight.
  void ZFitAllBounds(Bnd_Box& primary, Bnd_Box& graphic) const override;

  // The full redraw under way (a number new for each, never 0), 0 outside
  // one.
  static unsigned int fullRedraw();
  // The redraw under way, full or of the immediate layers alone (a number
  // new for each, never 0; a full one's is its fullRedraw), 0 outside one
  // (mitcad#5399).
  static unsigned int pass();
  // The number of this view's last full redraw, 0 before the first.
  unsigned int lastFullRedraw() const { return m_lastFullRedraw; }

  // The scene kept from the last full redraw still shows what is displayed,
  // though it was invalidated since: the next frame draws only the
  // immediate layers over it. Only for a caller that saw the view valid and
  // knows that nothing but the immediate layers changed after that
  // (OcctViewer::handleSelectionPoly, mitcad#5721).
  void keepScene() { myBackBufferRestored = true; }

private:
  std::vector<Bnd_Box> m_groups;
  unsigned int m_lastFullRedraw = 0;
  std::shared_ptr<BodyStencilFrame> m_bodyFrame;
};

// OCCT's driver with BodyStencilStructure for every structure and
// BodyStencilView for every view.
class BodyStencilDriver : public OpenGl_GraphicDriver {
public:
  BodyStencilDriver(const occ::handle<Aspect_DisplayConnection>& display, bool initialize)
      : OpenGl_GraphicDriver(display, initialize) {}

  occ::handle<Graphic3d_CStructure> CreateStructure(const occ::handle<Graphic3d_StructureManager>& manager) override;
  occ::handle<Graphic3d_CView> CreateView(const occ::handle<Graphic3d_StructureManager>& manager) override;
};

// The frame's finish: an object without picks, last in the visible edges'
// layer (display priority Topmost), that draws the second pass. With
// `highlights`, the highlights' finish, last in the top layer
// (BodyStencilFrame::finishHighlights, mitcad#5399).
class BodyStencilFinisher : public AIS_InteractiveObject {
  DEFINE_STANDARD_RTTI_INLINE(BodyStencilFinisher, AIS_InteractiveObject)
public:
  explicit BodyStencilFinisher(std::shared_ptr<BodyStencilFrame> frame, bool highlights = false);

  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>& manager,
               const occ::handle<Prs3d_Presentation>& presentation, const int mode) override;
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}

private:
  std::shared_ptr<BodyStencilFrame> m_frame;
  bool m_highlights = false;
};

} // namespace mitcad
