// SPDX-License-Identifier: MIT
#pragma once

// Ground shadows and Ambient occlusion in the shaded modeling view
// (mitcad#8209, GitHub mitcad/Mitcad#2170; Preferences › 3D View › Light
// sources, app/command-notes/ground-shadows.md). Neither starts the renderer
// nor adds anything that can be picked or that a fit meets.
//
// Ground shadows: a soft shadow on the plane through the lowest point of the
// bodies shown, as if the light came from the whole sky above. The bodies are
// drawn once from below, straight up, into a small depth buffer; what it
// holds says where a body stands over the ground and how high, and its lowest
// value is the ground. The covered part, blurred, is the shadow: a narrow one
// where a body touches the ground and a wide one that a body higher up keeps.
// It is made again only when a body moved, was shown, hidden or drawn anew;
// a turn of the camera draws the same picture. It is drawn over the layout
// grid and under everything else, in every frame, the lighter ones of a
// motion too, and left out while the camera looks at the ground from below,
// as the rendered view's ground is.
//
// Ambient occlusion: what lies near a point in front of its face takes light
// from it. Read from the faces' own depth (BodyStencilFrame::keepOwnDepth),
// so that it follows the geometry and nothing else, in the screen's pixels
// around each one, up to a part of the model's size away; the colours the
// bodies' faces were drawn in are multiplied by it before their edges and
// anything else is drawn, which keep their colours. Not in the lighter frames
// of a motion (view/MotionRelief.hpp) nor in a stereo picture, whose second
// eye keeps no depth.
//
// Both belong to one view's frame, in its OpenGL context.

#include <cstdint>
#include <memory>
#include <vector>

#include <AIS_InteractiveObject.hxx>
#include <Bnd_Box.hxx>
#include <OpenGl_Workspace.hxx>
#include <Prs3d_Presentation.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <QString>
#include <SelectMgr_Selection.hxx>

class OpenGl_Context;
class OpenGl_View;

namespace mitcad {

class BodyStencilFrame;
class BodyStencilStructure;

class ShadingEffects {
public:
  struct Wanted {
    bool groundShadows = false;
    bool ambientOcclusion = false;
    bool operator==(const Wanted& other) const {
      return groundShadows == other.groundShadows && ambientOcclusion == other.ambientOcclusion;
    }
  };

  ShadingEffects() = default;
  ShadingEffects(const ShadingEffects&) = delete;
  ShadingEffects& operator=(const ShadingEffects&) = delete;

  // What the next frames draw; whether that changed.
  bool setWanted(const Wanted& wanted);
  const Wanted& wanted() const { return m_wanted; }
  // What the view shows changed (OcctViewer::sceneChanged): the shadow is
  // made again with the next frame.
  void sceneChanged() { m_shadowStale = true; }

  // The shadow into the frame under way (GroundShadowObject's element).
  void drawGroundShadow(const occ::handle<OpenGl_Workspace>& workspace);
  // The bodies' faces in the drawn framebuffer, whose stencil has their
  // numbers, darkened by the faces' depth in `depth`, a texture without
  // samples of the framebuffer's `width` and `height`.
  void drawOcclusion(const occ::handle<OpenGl_Workspace>& workspace, unsigned int depth, int width, int height);
  // How the occlusion is drawn, logged when it changes.
  void noteOcclusion(const QString& state);
  // The textures, framebuffers and programs let go.
  void release(OpenGl_Context* context);

private:
  // The bodies that are shown, whether the camera sees them or not, the box
  // round them, and a number of where and which they are.
  struct Casters {
    std::vector<const BodyStencilStructure*> structures;
    Bnd_Box box;
    std::uint64_t signature = 0;
  };
  static Casters castersOf(const OpenGl_View& view);
  // The shadow's texture from the casters, or why there is none.
  bool makeGroundShadow(const occ::handle<OpenGl_Workspace>& workspace, const Casters& casters, QString& why);
  bool makeOcclusionTarget(const occ::handle<OpenGl_Context>& gl, int width, int height);
  void noteShadow(const QString& state);

  struct Program {
    unsigned int id = 0;
    bool failed = false;
  };
  // The program of these shaders, made at its first use; false when the
  // driver cannot make it (not tried again).
  static bool ready(const occ::handle<OpenGl_Context>& gl, Program& program, const char* vertex, const char* fragment);

  Wanted m_wanted;
  QString m_notedShadow;
  QString m_notedOcclusion;

  // The shadow: whether it is to be made again, of which bodies it is, and
  // whether there is one; where it lies (mm) and how wide its square is.
  bool m_shadowStale = true;
  std::uint64_t m_shadowSignature = 0;
  bool m_shadowMade = false;
  QString m_shadowWhy;
  double m_centreX = 0.0;
  double m_centreY = 0.0;
  double m_ground = 0.0;
  double m_side = 0.0;
  unsigned int m_fromBelow = 0;      // the framebuffer seen from below
  unsigned int m_fromBelowDepth = 0; // its depth, a renderbuffer
  unsigned int m_shadow = 0;         // the shadow, a texture
  Program m_shadowProgram;

  // The occlusion before it is smoothed: a framebuffer with one texture.
  unsigned int m_shade = 0;
  unsigned int m_shadeTexture = 0;
  int m_shadeWidth = 0;
  int m_shadeHeight = 0;
  Program m_occlusionProgram;
  Program m_smoothProgram;
};

// What draws the shadow in the layout grid's layer: an object without picks
// and without bounds, as BodyStencilFinisher.
class GroundShadowObject : public AIS_InteractiveObject {
  DEFINE_STANDARD_RTTI_INLINE(GroundShadowObject, AIS_InteractiveObject)
public:
  explicit GroundShadowObject(std::shared_ptr<BodyStencilFrame> frame);

  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>& manager,
               const occ::handle<Prs3d_Presentation>& presentation, const int mode) override;
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}

private:
  std::shared_ptr<BodyStencilFrame> m_frame;
};

} // namespace mitcad
