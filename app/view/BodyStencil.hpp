// SPDX-License-Identifier: MIT
#pragma once

#include <cstdint>
#include <memory>
#include <vector>

#include <AIS_InteractiveObject.hxx>
#include <Aspect_DisplayConnection.hxx>
#include <Graphic3d_CStructure.hxx>
#include <Graphic3d_PolygonOffset.hxx>
#include <Graphic3d_StructureManager.hxx>
#include <OpenGl_GraphicDriver.hxx>
#include <OpenGl_Structure.hxx>
#include <OpenGl_StructureShadow.hxx>
#include <OpenGl_View.hxx>
#include <OpenGl_Workspace.hxx>
#include <Prs3d_Presentation.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <QString>
#include <SelectMgr_Selection.hxx>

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
// buffer where its faces are the nearest, and its edges are drawn twice:
//
// 1. In their layer (the visible edges' layer), where the nearest face is
//    one of the body's own: against the faces' depth with the offset, as
//    before (a body's own edges never stitch on its faces).
// 2. After every body's first pass, by the frame's finish (an object of
//    its own, last in that layer): the depth buffer is copied aside, the
//    bodies' faces are drawn again into the depth alone, nearer by a part
//    of a pixel's slope than without an offset (kOtherFactor, and the
//    smallest depth steps), the
//    edges are drawn where the nearest face is another body's (or none)
//    against that depth, and the copied depth is put back, so that
//    everything drawn later (sketches on the faces, highlights) meets the
//    faces' depth as before. Since mitcad#5450, where OCCT can test a line
//    at its centre (port patch 1840, OpenGl_ShaderManager::
//    SetLineFacesDepth), the faces are drawn there with kCentreFactor (no
//    slope offset), that depth is copied into a texture and the depth
//    copied aside is put back before the edges: they meet everything drawn
//    before them in that depth, and the faces' depth through OCCT's test:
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
// its faces needs nothing: OCCT draws a shadow's triangles with their own
// groups' aspect, so they keep their body's fill offset (the highlight
// look sets only the colours) and lie at their body's faces' depth: they
// show where those faces are the nearest and are hidden where those faces
// are. Shadows in other layers (the Browser's hover, in the immediate
// layers, whose redraws alone OCCT draws into a copy of the frame without
// its stencil) draw as before.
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
// pass's edges, draws the faces once more into the depth alone, nearer by
// kHighlightReach of a pixel's slope for each pixel of the highlights'
// widest line beyond one, and keeps that depth with the bodies' numbers (a
// copy of the depth and stencil buffer, BodyStencilFrame::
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

class BodyStencilFrame;
class BodyStencilStructure;

// A structure that takes part in the frame: a body's faces or edges, or
// the shadow of its edges.
class BodyStencilPart {
public:
  // Faces and Edges: a body's, in a full redraw. Highlight: a highlight's
  // lines on a body, in the immediate layers (mitcad#5399).
  enum class Role { None, Faces, Edges, Highlight };

  BodyStencilPart() = default;
  BodyStencilPart(const BodyStencilPart&) = delete;
  BodyStencilPart& operator=(const BodyStencilPart&) = delete;
  virtual ~BodyStencilPart() = default;

  // Its role now, its body's number and its body's faces' polygon offset.
  virtual Role role() const = 0;
  virtual std::uint8_t id() const = 0;
  virtual const Graphic3d_PolygonOffset& facesOffset() const = 0;
  // Whether it is drawn over its body's own edges at their depth (a
  // selection's shadow of them): its second pass then passes at the depth
  // they wrote.
  virtual bool coversEdges() const { return false; }
  // Drawn as OCCT draws it, for the frame's second pass.
  virtual void renderPlain(const occ::handle<OpenGl_Workspace>& workspace) const = 0;

  // The frame serial it was last noted in (BodyStencilFrame::drawn).
  mutable unsigned int noted = 0;
  // The redraw of the immediate layers it was last noted in
  // (BodyStencilFrame::drawnHighlight).
  mutable unsigned int notedHighlight = 0;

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
  // The part of a pixel's slope the faces keep in the second pass with the
  // test at the lines' centre (mitcad#5450, see above): none, as that test
  // compares a line with the face at its centre; brought nearer, they hid
  // the edges lying on them.
  static constexpr float kCentreFactor = 0.0f;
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
  // The polygon offset's factor of that pass for lines `lineWidth` device
  // pixels wide: kOtherFactor less kHighlightReach for each pixel beyond
  // one.
  static float highlightFactor(float lineWidth);

  // Called by a body's structure before it draws: opens the frame (clears
  // the stencil) when its first body structure draws in a full redraw
  // (BodyStencilView::fullRedraw). False outside one (OCCT's redraw of the
  // immediate layers alone, a hover's highlight), after the frame's finish
  // (the immediate layers of a full redraw) and when the framebuffer has no
  // stencil: drawn as before.
  bool begin(const occ::handle<OpenGl_Workspace>& workspace);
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

private:
  // A copy of the drawn framebuffer's depth (and stencil): a framebuffer
  // with one renderbuffer of its depth format and samples.
  struct DepthCopy {
    unsigned int framebuffer = 0;
    unsigned int renderbuffer = 0;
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
  // Whether the second pass can test its edges at their centre
  // (mitcad#5450): OCCT can, and neither the texture nor the line program
  // failed before in the depth copy's format.
  bool canTestAtCentre(const occ::handle<OpenGl_Context>& gl) const;
  // The faces' depth (drawn with kCentreFactor) copied into the texture
  // that the edges of the second pass are tested against at their centre;
  // false where it could not be (the texture takes m_depth's format,
  // samples and size).
  bool copyFacesDepth(const occ::handle<OpenGl_Context>& gl);
  // The second pass's edges drawn with OCCT's test of a line against that
  // texture at its centre (on) or without it again (off). False when it
  // could not be turned on (OCCT's line program with the test not made).
  bool testAtCentre(const occ::handle<OpenGl_Context>& gl, bool on);
  void releaseCentre(OpenGl_Context* context);
  void note(const QString& state);
  void noteHighlights(const QString& state);

  bool m_open = false;
  bool m_usable = false;
  // The full redraw (BodyStencilView::fullRedraw) the frame was opened in.
  unsigned int m_serial = 0;
  std::vector<const BodyStencilPart*> m_faces;
  std::vector<const BodyStencilPart*> m_edges;
  // The faces' depth while the second pass draws.
  DepthCopy m_depth;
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
};

// An OCCT structure that a body's faces or edges can take part in the frame
// as.
class BodyStencilStructure : public OpenGl_Structure, public BodyStencilPart {
  DEFINE_STANDARD_RTTI_INLINE(BodyStencilStructure, OpenGl_Structure)
public:
  explicit BodyStencilStructure(const occ::handle<Graphic3d_StructureManager>& manager)
      : OpenGl_Structure(manager) {}

  // A body's faces or edges with its number (1 to 255), `facesOffset` the
  // polygon offset its faces' aspect has; Role::None takes it out.
  void setRole(Role role, std::uint8_t id, const Graphic3d_PolygonOffset& facesOffset,
               const std::shared_ptr<BodyStencilFrame>& frame);
  Role role() const override { return m_role; }
  std::uint8_t id() const override { return m_id; }
  const Graphic3d_PolygonOffset& facesOffset() const override { return m_facesOffset; }
  // A highlight's lines are drawn over their body's edges (mitcad#5399).
  bool coversEdges() const override { return m_role == Role::Highlight; }
  // The frame it takes part in, none without a role.
  BodyStencilFrame* frame() const { return m_frame.get(); }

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
  Graphic3d_PolygonOffset m_facesOffset;
  std::shared_ptr<BodyStencilFrame> m_frame;
};

// OCCT's shadow of a body's structure (mitcad#5393): drawn in its body's
// edges' layer, the shadow of those edges (a selection's) takes part in the
// frame as them, with their number, drawn over them; any other shadow (of
// the faces, in another layer) is drawn as OCCT draws it.
class BodyStencilShadow : public OpenGl_StructureShadow, public BodyStencilPart {
  DEFINE_STANDARD_RTTI_INLINE(BodyStencilShadow, OpenGl_StructureShadow)
public:
  BodyStencilShadow(const occ::handle<Graphic3d_StructureManager>& manager,
                    const occ::handle<BodyStencilStructure>& body)
      : OpenGl_StructureShadow(manager, body), m_body(body) {}

  Role role() const override;
  std::uint8_t id() const override { return m_body->id(); }
  const Graphic3d_PolygonOffset& facesOffset() const override { return m_body->facesOffset(); }
  bool coversEdges() const override { return true; }

  void Render(const occ::handle<OpenGl_Workspace>& workspace) const override;
  void renderPlain(const occ::handle<OpenGl_Workspace>& workspace) const override {
    OpenGl_StructureShadow::Render(workspace);
  }

private:
  occ::handle<BodyStencilStructure> m_body;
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
  unsigned int m_lastFullRedraw = 0;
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
