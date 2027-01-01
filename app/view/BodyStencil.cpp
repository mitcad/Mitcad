// SPDX-License-Identifier: MIT
#include "BodyStencil.hpp"

#include "FarGroups.hpp"
#include "ViewportDepth.hpp"

#include <algorithm>
#include <cmath>
#include <limits>
#include <optional>
#include <unordered_map>
#include <utility>

#include <Aspect_Window.hxx>
#include <Graphic3d_DisplayPriority.hxx>
#include <Graphic3d_Group.hxx>
#include <Graphic3d_Layer.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Sequence.hxx>
#include <OpenGl_ArbFBO.hxx>
#include <OpenGl_Aspects.hxx>
#include <OpenGl_Context.hxx>
#include <OpenGl_Element.hxx>
#include <OpenGl_GlCore11Fwd.hxx>
#include <OpenGl_GlCore15.hxx>
#include <OpenGl_GlCore20.hxx>
#include <OpenGl_GlCore32.hxx>
#include <OpenGl_Group.hxx>
#include <OpenGl_RenderFilter.hxx>
#include <OpenGl_ShaderManager.hxx>
#include <OpenGl_TextureSet.hxx>
#include <QDebug>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

// The names OpenGL 3.0 gives them, where the headers OCCT brings have none.
#ifndef GL_READ_FRAMEBUFFER
#define GL_READ_FRAMEBUFFER 0x8CA8
#endif
#ifndef GL_DRAW_FRAMEBUFFER
#define GL_DRAW_FRAMEBUFFER 0x8CA9
#endif
#ifndef GL_READ_FRAMEBUFFER_BINDING
#define GL_READ_FRAMEBUFFER_BINDING 0x8CAA
#endif
#ifndef GL_DRAW_FRAMEBUFFER_BINDING
#define GL_DRAW_FRAMEBUFFER_BINDING 0x8CA6
#endif
#ifndef GL_FRAMEBUFFER
#define GL_FRAMEBUFFER 0x8D40
#endif
#ifndef GL_RENDERBUFFER
#define GL_RENDERBUFFER 0x8D41
#endif
#ifndef GL_RENDERBUFFER_BINDING
#define GL_RENDERBUFFER_BINDING 0x8CA7
#endif
#ifndef GL_FRAMEBUFFER_COMPLETE
#define GL_FRAMEBUFFER_COMPLETE 0x8CD5
#endif
#ifndef GL_DEPTH_ATTACHMENT
#define GL_DEPTH_ATTACHMENT 0x8D00
#endif
#ifndef GL_STENCIL_ATTACHMENT
#define GL_STENCIL_ATTACHMENT 0x8D20
#endif
#ifndef GL_DEPTH_STENCIL_ATTACHMENT
#define GL_DEPTH_STENCIL_ATTACHMENT 0x821A
#endif
#ifndef GL_DEPTH
#define GL_DEPTH 0x1801
#endif
#ifndef GL_STENCIL
#define GL_STENCIL 0x1802
#endif
#ifndef GL_FRAMEBUFFER_ATTACHMENT_OBJECT_TYPE
#define GL_FRAMEBUFFER_ATTACHMENT_OBJECT_TYPE 0x8CD0
#endif
#ifndef GL_FRAMEBUFFER_ATTACHMENT_OBJECT_NAME
#define GL_FRAMEBUFFER_ATTACHMENT_OBJECT_NAME 0x8CD1
#endif
#ifndef GL_FRAMEBUFFER_ATTACHMENT_COMPONENT_TYPE
#define GL_FRAMEBUFFER_ATTACHMENT_COMPONENT_TYPE 0x8211
#endif
#ifndef GL_FRAMEBUFFER_ATTACHMENT_DEPTH_SIZE
#define GL_FRAMEBUFFER_ATTACHMENT_DEPTH_SIZE 0x8216
#endif
#ifndef GL_FRAMEBUFFER_ATTACHMENT_STENCIL_SIZE
#define GL_FRAMEBUFFER_ATTACHMENT_STENCIL_SIZE 0x8217
#endif
#ifndef GL_FRAMEBUFFER_DEFAULT
#define GL_FRAMEBUFFER_DEFAULT 0x8218
#endif
#ifndef GL_DEPTH24_STENCIL8
#define GL_DEPTH24_STENCIL8 0x88F0
#endif
#ifndef GL_DEPTH32F_STENCIL8
#define GL_DEPTH32F_STENCIL8 0x8CAD
#endif
#ifndef GL_DEPTH_COMPONENT16
#define GL_DEPTH_COMPONENT16 0x81A5
#endif
#ifndef GL_DEPTH_COMPONENT24
#define GL_DEPTH_COMPONENT24 0x81A6
#endif
#ifndef GL_DEPTH_COMPONENT32
#define GL_DEPTH_COMPONENT32 0x81A7
#endif
#ifndef GL_DEPTH_COMPONENT32F
#define GL_DEPTH_COMPONENT32F 0x8CAC
#endif
#ifndef GL_SAMPLES
#define GL_SAMPLES 0x80A9
#endif
#ifndef GL_FLOAT
#define GL_FLOAT 0x1406
#endif
#ifndef GL_UNSIGNED_SHORT
#define GL_UNSIGNED_SHORT 0x1403
#endif
#ifndef GL_UNSIGNED_INT
#define GL_UNSIGNED_INT 0x1405
#endif
#ifndef GL_DEPTH_COMPONENT
#define GL_DEPTH_COMPONENT 0x1902
#endif
#ifndef GL_DEPTH_STENCIL
#define GL_DEPTH_STENCIL 0x84F9
#endif
#ifndef GL_UNSIGNED_INT_24_8
#define GL_UNSIGNED_INT_24_8 0x84FA
#endif
#ifndef GL_FLOAT_32_UNSIGNED_INT_24_8_REV
#define GL_FLOAT_32_UNSIGNED_INT_24_8_REV 0x8DAD
#endif
#ifndef GL_TEXTURE_2D_MULTISAMPLE
#define GL_TEXTURE_2D_MULTISAMPLE 0x9100
#endif
#ifndef GL_TEXTURE_BINDING_2D_MULTISAMPLE
#define GL_TEXTURE_BINDING_2D_MULTISAMPLE 0x9104
#endif
#ifndef GL_TEXTURE_BINDING_2D
#define GL_TEXTURE_BINDING_2D 0x8069
#endif
#ifndef GL_TEXTURE_COMPARE_MODE
#define GL_TEXTURE_COMPARE_MODE 0x884C
#endif
#ifndef GL_CLAMP_TO_EDGE
#define GL_CLAMP_TO_EDGE 0x812F
#endif
#ifndef GL_ACTIVE_TEXTURE
#define GL_ACTIVE_TEXTURE 0x84E0
#endif
#ifndef GL_TEXTURE0
#define GL_TEXTURE0 0x84C0
#endif
#ifndef GL_MULTISAMPLE
#define GL_MULTISAMPLE 0x809D
#endif
#ifndef GL_SAMPLE_ALPHA_TO_COVERAGE
#define GL_SAMPLE_ALPHA_TO_COVERAGE 0x809E
#endif
#ifndef GL_DEPTH_CLAMP
#define GL_DEPTH_CLAMP 0x864F
#endif
#ifndef GL_POLYGON_MODE
#define GL_POLYGON_MODE 0x0B40
#endif
#ifndef GL_CURRENT_PROGRAM
#define GL_CURRENT_PROGRAM 0x8B8D
#endif
#ifndef GL_LINK_STATUS
#define GL_LINK_STATUS 0x8B82
#endif
#ifndef GL_VERTEX_SHADER
#define GL_VERTEX_SHADER 0x8B31
#endif
#ifndef GL_FRAGMENT_SHADER
#define GL_FRAGMENT_SHADER 0x8B30
#endif

namespace mitcad {

namespace {

// The framebuffer drawn into now.
GLint drawnFramebuffer(const occ::handle<OpenGl_Context>& gl) {
  GLint framebuffer = 0;
  gl->core11fwd->glGetIntegerv(GL_DRAW_FRAMEBUFFER_BINDING, &framebuffer);
  return framebuffer;
}

// A parameter of the drawn framebuffer's depth or stencil attachment, 0 when
// the attachment holds nothing (asked first: asking more of an empty
// attachment is an OpenGL error).
GLint attachmentParameter(const occ::handle<OpenGl_Context>& gl, GLint framebuffer, bool stencil, GLenum name) {
  const GLenum attachment =
      framebuffer == 0 ? (stencil ? GL_STENCIL : GL_DEPTH) : (stencil ? GL_STENCIL_ATTACHMENT : GL_DEPTH_ATTACHMENT);
  GLint type = GL_NONE;
  gl->arbFBO->glGetFramebufferAttachmentParameteriv(GL_DRAW_FRAMEBUFFER, attachment,
                                                    GL_FRAMEBUFFER_ATTACHMENT_OBJECT_TYPE, &type);
  if (type == GL_NONE) {
    return 0;
  }
  if (name == GL_FRAMEBUFFER_ATTACHMENT_OBJECT_TYPE) {
    return type;
  }
  if (name == GL_FRAMEBUFFER_ATTACHMENT_OBJECT_NAME && type == GL_FRAMEBUFFER_DEFAULT) {
    return 0;
  }
  GLint value = 0;
  gl->arbFBO->glGetFramebufferAttachmentParameteriv(GL_DRAW_FRAMEBUFFER, attachment, name, &value);
  return value;
}

// The drawn framebuffer's depth format, as a renderbuffer of the depth copy
// takes it (a depth copy needs the very format); 0 when it is not one of
// OpenGL's depth formats.
struct DepthFormat {
  GLenum internal = 0;
  bool stencil = false; // depth and stencil in one buffer
};

DepthFormat depthFormatOf(const occ::handle<OpenGl_Context>& gl, GLint framebuffer) {
  DepthFormat format;
  const GLint bits = attachmentParameter(gl, framebuffer, false, GL_FRAMEBUFFER_ATTACHMENT_DEPTH_SIZE);
  if (bits <= 0) {
    return format;
  }
  const bool floating =
      attachmentParameter(gl, framebuffer, false, GL_FRAMEBUFFER_ATTACHMENT_COMPONENT_TYPE) == GL_FLOAT;
  const GLint stencilType = attachmentParameter(gl, framebuffer, true, GL_FRAMEBUFFER_ATTACHMENT_OBJECT_TYPE);
  bool shared = false;
  if (stencilType != 0) {
    shared = framebuffer == 0 ||
             attachmentParameter(gl, framebuffer, false, GL_FRAMEBUFFER_ATTACHMENT_OBJECT_NAME) ==
                 attachmentParameter(gl, framebuffer, true, GL_FRAMEBUFFER_ATTACHMENT_OBJECT_NAME);
  }
  if (shared) {
    format.stencil = true;
    format.internal = bits == 32 && floating ? GL_DEPTH32F_STENCIL8 : bits == 24 && !floating ? GL_DEPTH24_STENCIL8 : 0;
  } else if (bits == 32) {
    format.internal = floating ? GL_DEPTH_COMPONENT32F : GL_DEPTH_COMPONENT32;
  } else if (bits == 24 && !floating) {
    format.internal = GL_DEPTH_COMPONENT24;
  } else if (bits == 16 && !floating) {
    format.internal = GL_DEPTH_COMPONENT16;
  }
  return format;
}

// The pixel format and type a depth texture of `internal` is made with
// (mitcad#5450, BodyStencilFrame::copyFacesDepth); false for another format.
bool depthTextureLayout(GLenum internal, GLenum& format, GLenum& type) {
  switch (internal) {
  case GL_DEPTH24_STENCIL8:
    format = GL_DEPTH_STENCIL;
    type = GL_UNSIGNED_INT_24_8;
    return true;
  case GL_DEPTH32F_STENCIL8:
    format = GL_DEPTH_STENCIL;
    type = GL_FLOAT_32_UNSIGNED_INT_24_8_REV;
    return true;
  case GL_DEPTH_COMPONENT16:
    format = GL_DEPTH_COMPONENT;
    type = GL_UNSIGNED_SHORT;
    return true;
  case GL_DEPTH_COMPONENT24:
  case GL_DEPTH_COMPONENT32:
    format = GL_DEPTH_COMPONENT;
    type = GL_UNSIGNED_INT;
    return true;
  case GL_DEPTH_COMPONENT32F:
    format = GL_DEPTH_COMPONENT;
    type = GL_FLOAT;
    return true;
  default:
    return false;
  }
}

// A step of the depth buffer of `internal` in window depth (0 to 1), as a
// polygon offset's unit takes it: 2 to the minus bits of a fixed-point
// depth, and a step near the far end of a floating-point one (2 to the
// minus 24; the line's own depth in the shader is a 32-bit float, so no
// finer).
float depthStep(GLenum internal) {
  const int bits = internal == GL_DEPTH_COMPONENT16 ? 16 : 24;
  return std::ldexp(1.0f, -bits);
}

// The finisher's element: the frame's second pass (the highlights' with
// `highlights`), drawn in OCCT's pass of the opaque parts only (an element
// that is no fill is skipped by its pass of the see-through ones).
class FinishElement final : public OpenGl_Element {
public:
  FinishElement(std::shared_ptr<BodyStencilFrame> frame, bool highlights)
      : m_frame(std::move(frame)), m_highlights(highlights) {}

  void Render(const occ::handle<OpenGl_Workspace>& workspace) const override {
    if (m_highlights) {
      m_frame->finishHighlights(workspace);
    } else {
      m_frame->finish(workspace);
    }
  }
  void Release(OpenGl_Context* context) override { m_frame->release(context); }
  bool IsFillDrawMode() const override { return false; }

private:
  std::shared_ptr<BodyStencilFrame> m_frame;
  bool m_highlights = false;
};

// A depth texture of `internal` (its pixels as depthTextureLayout gives them)
// in `texture`, multisample with `samples`; `held` is the target it was first
// bound to, which it keeps: a new one for another.
void makeDepthTexture(const occ::handle<OpenGl_Context>& gl, unsigned int& texture, unsigned int& held, int samples,
                      GLenum internal, int width, int height, GLenum format, GLenum type) {
  OpenGl_GlCore11Fwd* f = gl->core11fwd;
  const bool multisample = samples > 0;
  const GLenum target = multisample ? GL_TEXTURE_2D_MULTISAMPLE : GL_TEXTURE_2D;
  if (texture != 0 && target != held) {
    f->glDeleteTextures(1, &texture);
    texture = 0;
  }
  if (texture == 0) {
    f->glGenTextures(1, &texture);
  }
  held = target;
  GLint bound = 0;
  f->glGetIntegerv(multisample ? GL_TEXTURE_BINDING_2D_MULTISAMPLE : GL_TEXTURE_BINDING_2D, &bound);
  f->glBindTexture(target, texture);
  if (multisample) {
    gl->core32->glTexImage2DMultisample(GL_TEXTURE_2D_MULTISAMPLE, samples, internal, width, height, GL_TRUE);
  } else {
    f->glTexImage2D(GL_TEXTURE_2D, 0, static_cast<GLint>(internal), width, height, 0, format, type, nullptr);
    // One level, read pixel by pixel as depth values.
    f->glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);
    f->glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
    f->glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
    f->glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
    f->glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_COMPARE_MODE, GL_NONE);
  }
  f->glBindTexture(target, static_cast<GLuint>(bound));
}

// A triangle over the whole view whose fragments write the depth kept for
// their sample (mitcad#8086, BodyStencilFrame::drawDepth): reading
// gl_SampleID runs them once a sample.
constexpr const char* kDepthVertexShader = "#version 400\n"
                                           "void main() {\n"
                                           "  gl_Position = vec4(gl_VertexID == 1 ? 3.0 : -1.0,\n"
                                           "                     gl_VertexID == 2 ? 3.0 : -1.0, 0.0, 1.0);\n"
                                           "}\n";
constexpr const char* kDepthFragmentShader = "#version 400\n"
                                             "uniform sampler2D depthKept;\n"
                                             "void main() {\n"
                                             "  gl_FragDepth = texelFetch(depthKept, ivec2(gl_FragCoord.xy), 0).r;\n"
                                             "}\n";
constexpr const char* kDepthSamplesFragmentShader =
    "#version 400\n"
    "uniform sampler2DMS depthKept;\n"
    "void main() {\n"
    "  gl_FragDepth = texelFetch(depthKept, ivec2(gl_FragCoord.xy), gl_SampleID).r;\n"
    "}\n";

// The program of the two shaders, linked; 0 when the driver cannot make it.
GLuint makeDepthProgram(const occ::handle<OpenGl_Context>& gl, bool multisample) {
  OpenGl_GlCore20* g = gl->core20fwd;
  const GLuint program = g->glCreateProgram();
  for (const GLenum stage : {GL_VERTEX_SHADER, GL_FRAGMENT_SHADER}) {
    const char* source = stage == GL_VERTEX_SHADER ? kDepthVertexShader
                         : multisample             ? kDepthSamplesFragmentShader
                                                   : kDepthFragmentShader;
    const GLuint shader = g->glCreateShader(stage);
    g->glShaderSource(shader, 1, &source, nullptr);
    g->glCompileShader(shader);
    g->glAttachShader(program, shader);
    g->glDeleteShader(shader); // with the program
  }
  g->glLinkProgram(program);
  GLint linked = GL_FALSE;
  g->glGetProgramiv(program, GL_LINK_STATUS, &linked);
  if (linked == GL_FALSE) {
    g->glDeleteProgram(program);
    return 0;
  }
  return program;
}

} // namespace

bool BodyStencilFrame::isOpen() const {
  const unsigned int redraw = BodyStencilView::fullRedraw();
  return redraw != 0 && redraw == m_serial && m_open && m_usable;
}

bool BodyStencilFrame::drawLayerFaces(const occ::handle<OpenGl_Workspace>& workspace, Graphic3d_ZLayerId layer) {
  const unsigned int redraw = BodyStencilView::fullRedraw();
  if (redraw != 0 && redraw != m_countedRedraw) {
    m_countedRedraw = redraw;
    m_bodiesDrawn = 0;
    m_bodyDraws = 0;
    m_lighter = m_motionLook != MotionLook::Full;
  }
  if (redraw == 0 || m_lighter || redraw == m_serial || (redraw == m_lookedRedraw && layer == m_lookedLayer)) {
    return false; // no full redraw, a lighter one, opened in it already, or this layer looked through
  }
  m_lookedRedraw = redraw;
  m_lookedLayer = layer;
  // The bodies' faces OCCT is about to draw in this layer, by its own
  // rules (OpenGl_LayerList::renderLayer).
  const occ::handle<Graphic3d_Layer> structures = workspace->View()->Layer(layer);
  if (structures.IsNull()) {
    return false;
  }
  const int viewId = workspace->View()->Identification();
  std::vector<const BodyStencilPart*> faces;
  for (int priority = Graphic3d_DisplayPriority_Bottom; priority <= Graphic3d_DisplayPriority_Topmost; ++priority) {
    const NCollection_IndexedMap<const Graphic3d_CStructure*>& drawn =
        structures->Structures(static_cast<Graphic3d_DisplayPriority>(priority));
    for (int i = 1; i <= drawn.Extent(); ++i) {
      const Graphic3d_CStructure* structure = drawn.FindKey(i);
      if (structure->IsCulled() || !structure->IsVisible(viewId)) {
        continue;
      }
      const auto* part = dynamic_cast<const BodyStencilStructure*>(structure);
      if (part != nullptr && part->role() == BodyStencilPart::Role::Faces && part->frame() == this) {
        faces.push_back(part);
      }
    }
  }
  if (faces.empty()) {
    return false;
  }
  // A frame left open by an earlier redraw (no finisher drawn in it) is
  // dropped with its structures.
  m_open = true;
  m_usable = false;
  m_serial = redraw; // never 0, a structure's "never noted"
  m_faces.clear();
  m_edges.clear();
  m_keptSerial = 0; // kept again by this frame's finish
  m_keptView = nullptr;
  m_ownSerial = 0; // kept again below
  m_ownView = nullptr;
  m_copied = false;
  m_copyWhy.clear();
  m_centreHeld = false;
  const occ::handle<OpenGl_Context>& gl = workspace->GetGlContext();
  if (gl->arbFBO == nullptr || gl->arbFBOBlit == nullptr) {
    note(QStringLiteral("with the faces' offset (the driver cannot copy a depth buffer)"));
    m_effects.noteOcclusion(QStringLiteral("not drawn, the driver cannot copy a depth buffer"));
    return true;
  }
  const GLint framebuffer = drawnFramebuffer(gl);
  if (attachmentParameter(gl, framebuffer, true, GL_FRAMEBUFFER_ATTACHMENT_STENCIL_SIZE) <= 0) {
    note(QStringLiteral("with the faces' offset (no stencil buffer)"));
    m_effects.noteOcclusion(QStringLiteral("not drawn, no stencil buffer"));
    return true;
  }
  m_usable = true;
  OpenGl_GlCore11Fwd* f = gl->core11fwd;
  f->glStencilMask(0xFF);
  f->glClearStencil(0);
  f->glClear(GL_STENCIL_BUFFER_BIT);
  // What lies under the faces (nothing, as a rule), for their depth with
  // the offset. Where it cannot be copied each body's faces are drawn in
  // their turn with their offset, and numbered by it.
  m_copied = copyDepth(gl, m_depth, false, GL_DEPTH_BUFFER_BIT, m_copyWhy);
  if (!m_copied) {
    noteFaces(QStringLiteral("with the faces' offset (%1)").arg(m_copyWhy));
    m_effects.noteOcclusion(QStringLiteral("not drawn, %1").arg(m_copyWhy));
    return true;
  }
  m_faces = std::move(faces);
  for (const BodyStencilPart* part : m_faces) {
    part->noted = m_serial;
  }
  m_bodiesDrawn += static_cast<int>(m_faces.size());
  GLboolean depthMask = GL_TRUE;
  f->glGetBooleanv(GL_DEPTH_WRITEMASK, &depthMask);
  GLint depthFunc = GL_LEQUAL;
  f->glGetIntegerv(GL_DEPTH_FUNC, &depthFunc);
  // Seen by their own depth, each sample in the colour of the face in sight
  // there (mitcad#7106); then the depth that everything after them meets.
  drawFaces(workspace, kCentreFactor, true);
  keepOwnDepth(workspace);
  if (m_effects.wanted().ambientOcclusion) {
    drawOcclusion(workspace); // over the faces, under all that is drawn after them (mitcad#8209)
  }
  QString why;
  if (!copyDepth(gl, m_depth, true, GL_DEPTH_BUFFER_BIT, why)) {
    f->glClear(GL_DEPTH_BUFFER_BIT);
  }
  drawFaces(workspace, std::nullopt, false);
  f->glDepthFunc(static_cast<GLenum>(depthFunc));
  f->glDepthMask(depthMask);
  noteFaces(QStringLiteral("at the faces' own depth"));
  return true;
}

void BodyStencilFrame::drawn(const BodyStencilPart* part, bool edges) {
  if (!m_open || part->noted == m_serial) {
    return;
  }
  part->noted = m_serial;
  countPlain(!edges);
  (edges ? m_edges : m_faces).push_back(part);
}

void BodyStencilFrame::drawFaces(const occ::handle<OpenGl_Workspace>& workspace, std::optional<float> factor,
                                 bool seen) {
  const occ::handle<OpenGl_Context>& gl = workspace->GetGlContext();
  OpenGl_GlCore11Fwd* f = gl->core11fwd;
  f->glDepthMask(GL_TRUE);
  f->glDepthFunc(GL_LEQUAL);
  if (seen) {
    f->glEnable(GL_STENCIL_TEST);
    f->glStencilMask(0xFF);
    f->glStencilOp(GL_KEEP, GL_KEEP, GL_REPLACE);
  }
  const bool colors = gl->ColorMask();
  if (!seen) {
    gl->SetColorMask(false);
  }
  m_bodyDraws += static_cast<int>(m_faces.size());
  for (const BodyStencilPart* faces : m_faces) {
    if (seen) {
      f->glStencilFunc(GL_ALWAYS, static_cast<GLint>(faces->id()), 0xFF);
    }
    // OCCT's record of the offset is the faces' own (their aspect then
    // changes nothing), OpenGL's the one asked for.
    gl->SetPolygonOffset(faces->facesOffset());
    if (factor) {
      f->glPolygonOffset(*factor, kOtherUnits);
    }
    faces->renderPlain(workspace);
  }
  const Graphic3d_PolygonOffset applied = gl->PolygonOffset();
  f->glPolygonOffset(applied.Factor, applied.Units);
  if (!seen) {
    gl->SetColorMask(colors);
  } else {
    f->glDisable(GL_STENCIL_TEST);
  }
}

void BodyStencilFrame::keepOwnDepth(const occ::handle<OpenGl_Workspace>& workspace) {
  const occ::handle<OpenGl_Context>& gl = workspace->GetGlContext();
  // The texture is not tried again in a format it could not be made in
  // (copyFacesDepth).
  m_centreHeld = canTestAtCentre(gl) && copyFacesDepth(gl);
  m_ownInTexture = m_centreHeld;
  QString why;
  if (m_centreHeld || copyDepth(gl, m_own, false, GL_DEPTH_BUFFER_BIT, why)) {
    m_ownSerial = m_serial;
    m_ownView = workspace->View();
  }
}

bool BodyStencilFrame::ownDepthKept(const occ::handle<OpenGl_Workspace>& workspace, QString& why) const {
  const auto* view = dynamic_cast<const BodyStencilView*>(workspace->View());
  if (view == nullptr || m_ownSerial == 0 || m_ownView != static_cast<const void*>(workspace->View()) ||
      view->lastFullRedraw() != m_ownSerial) {
    why = QStringLiteral("the frame under them kept no depth");
    return false;
  }
  if (view->Camera()->IsStereo()) {
    why = QStringLiteral("a stereo picture");
    return false;
  }
  return true;
}

bool BodyStencilFrame::ownDepthFits(const occ::handle<OpenGl_Context>& gl, QString& why) const {
  // Of a frame of another size (a snapshot's): not this one's pixels.
  const int* viewport = gl->Viewport();
  if (viewport[0] + viewport[2] != (m_ownInTexture ? m_centreWidth : m_own.width) ||
      viewport[1] + viewport[3] != (m_ownInTexture ? m_centreHeight : m_own.height)) {
    why = QStringLiteral("the frame under them has another size");
    return false;
  }
  return true;
}

bool BodyStencilFrame::putOwnNumbers(const occ::handle<OpenGl_Context>& gl, QString& why) {
  if (!ownDepthFits(gl, why)) {
    return false;
  }
  DepthCopy texture;
  texture.framebuffer = m_centre;
  texture.width = m_centreWidth;
  texture.height = m_centreHeight;
  texture.samples = m_centreSamples;
  texture.format = m_centreFormat;
  return copyDepth(gl, texture, true, GL_STENCIL_BUFFER_BIT, why);
}

bool BodyStencilFrame::ownDepthForMarks(const occ::handle<OpenGl_Context>& gl, QString& why) {
  if (!ownDepthFits(gl, why)) {
    return false;
  }
  const GLint draw = drawnFramebuffer(gl);
  const DepthFormat format = depthFormatOf(gl, draw);
  GLint samples = 0;
  gl->core11fwd->glGetIntegerv(GL_SAMPLES, &samples);
  if (format.internal == 0 || !format.stencil) {
    why = QStringLiteral("the depth buffer's format is not one a copy can take");
    return false;
  }
  // The marks go back into the drawn framebuffer: what was kept has to be of
  // its format and samples.
  if (format.internal != (m_ownInTexture ? m_centreFormat : m_own.format) ||
      samples != (m_ownInTexture ? m_centreSamples : m_own.samples)) {
    why = QStringLiteral("the depth buffer could not be put back");
    return false;
  }
  const int* viewport = gl->Viewport();
  if (!makeCopy(gl, m_marks, format.internal, true, samples, viewport[0] + viewport[2], viewport[1] + viewport[3],
                why)) {
    return false;
  }
  if (drawsDepthBack(gl)) {
    // Drawn on next, so drawn and not copied (mitcad#8086).
    const GLint drawnInto = drawnFramebuffer(gl);
    gl->arbFBO->glBindFramebuffer(GL_DRAW_FRAMEBUFFER, m_marks.framebuffer);
    const bool drawn = drawDepth(gl, m_ownInTexture ? m_centreDepth : m_own.texture, samples);
    gl->arbFBO->glBindFramebuffer(GL_DRAW_FRAMEBUFFER, static_cast<GLuint>(drawnInto));
    if (drawn) {
      return true;
    }
  }
  if (!blitCopy(gl, m_ownInTexture ? m_centre : m_own.framebuffer, m_marks.framebuffer, GL_DEPTH_BUFFER_BIT)) {
    m_marks.failedFormat = m_marks.format;
    why = QStringLiteral("the depth buffer could not be copied");
    return false;
  }
  return true;
}

void BodyStencilFrame::finish(const occ::handle<OpenGl_Workspace>& workspace) {
  if (!m_open) {
    return;
  }
  m_open = false;
  const occ::handle<OpenGl_Context>& gl = workspace->GetGlContext();
  const auto done = [this] {
    m_faces.clear();
    m_edges.clear();
  };
  // A frame of an earlier redraw (none of its structures is drawn again).
  if (m_serial != BodyStencilView::fullRedraw()) {
    done();
    return;
  }
  // No edges in a style that draws none: the highlights' depth alone.
  const bool withEdges = !m_edges.empty();
  if (!m_usable || (!withEdges && !m_keepWanted) || !gl->ColorMask()) {
    done();
    return;
  }
  OpenGl_GlCore11Fwd* f = gl->core11fwd;
  GLboolean depthMask = GL_TRUE;
  f->glGetBooleanv(GL_DEPTH_WRITEMASK, &depthMask);
  GLint depthFunc = GL_LEQUAL;
  f->glGetIntegerv(GL_DEPTH_FUNC, &depthFunc);
  // Where the depth cannot be copied, the rest of the edges are drawn
  // against the faces with their offset, as before (the first pass drew
  // them only over their own faces). Without edges nothing here is drawn into
  // it: no copy.
  QString why = m_copyWhy;
  const bool copied = m_copied && (!withEdges || copyDepth(gl, m_depth, false, GL_DEPTH_BUFFER_BIT, why));
  if (!copied && withEdges) {
    note(QStringLiteral("with the faces' offset (%1)").arg(why));
  }
  // The test at the lines' center (mitcad#5450) where it can be: against
  // the depth that numbered the bodies (kCentreFactor, no slope offset) in
  // the texture, by OCCT's line programs. Without it, the faces with
  // kOtherFactor (nearer by 0.3 of a pixel's slope) in the depth buffer.
  const bool centre = copied && withEdges && m_centreHeld && testAtCentre(gl, true);
  if (copied && withEdges && !centre) {
    drawFaces(workspace, kOtherFactor, false);
  }
  if (copied) {
    f->glDepthMask(GL_TRUE); // the edges below meet one another
  }
  // The edges where another body's face is the nearest, or none: in front
  // of the depth buffer's depth (strictly: a body's edges drawn here stay
  // under what was drawn over them at their depth before) and, with the
  // test at their centre, not behind the faces' depth there. A selection's
  // shadow of them, listed after them (drawn after them in the first
  // pass), passes at the depth they wrote, so that it covers them here as
  // in the first pass (mitcad#5393).
  f->glEnable(GL_STENCIL_TEST);
  f->glStencilMask(0x00);
  f->glStencilOp(GL_KEEP, GL_KEEP, GL_KEEP);
  m_bodyDraws += static_cast<int>(m_edges.size());
  bool covers = false;
  for (const BodyStencilPart* edges : m_edges) {
    covers = covers || edges->coversEdges();
    const GLenum func = !copied              ? static_cast<GLenum>(depthFunc)
                        : edges->coversEdges() ? static_cast<GLenum>(GL_LEQUAL)
                                               : static_cast<GLenum>(GL_LESS);
    f->glDepthFunc(func);
    f->glStencilFunc(GL_NOTEQUAL, static_cast<GLint>(edges->id()), 0xFF);
    edges->renderPlain(workspace);
  }
  if (centre) {
    testAtCentre(gl, false);
  }
  f->glDisable(GL_STENCIL_TEST);
  f->glStencilMask(0xFF);
  // For the highlights' second pass in the immediate layers (mitcad#5399):
  // the depth with the bodies' numbers kept, and the faces drawn once more
  // into that copy, nearer by highlightFactor of a pixel's slope for their
  // widest line (the stencil test is off: the numbers stay as drawLayerFaces
  // wrote them). Not into the view's own depth, which the selection's fills
  // meet next (mitcad#7913).
  if (copied && m_keepWanted) {
    QString notKept;
    if (copyDepth(gl, m_kept, false, GL_DEPTH_BUFFER_BIT | GL_STENCIL_BUFFER_BIT, notKept)) {
      const GLint drawnInto = drawnFramebuffer(gl);
      // Drawn on next: its depth drawn too where a copied one is not drawn on
      // (mitcad#8086), from the highlights' own copy, which is free here.
      QString notDrawn;
      const bool drawsKept = drawsDepthBack(gl) && copyDepth(gl, m_highlightDepth, false, GL_DEPTH_BUFFER_BIT, notDrawn);
      gl->arbFBO->glBindFramebuffer(GL_DRAW_FRAMEBUFFER, m_kept.framebuffer);
      if (drawsKept) {
        drawDepth(gl, m_highlightDepth.texture, m_highlightDepth.samples);
      }
      drawFaces(workspace, highlightFactor(m_keptLineWidth), false);
      gl->arbFBO->glBindFramebuffer(GL_DRAW_FRAMEBUFFER, static_cast<GLuint>(drawnInto));
      m_keptSerial = m_serial;
      m_keptView = workspace->View();
    } else {
      noteHighlights(QStringLiteral("with the faces' offset (%1)").arg(notKept));
    }
  }
  f->glDepthFunc(static_cast<GLenum>(depthFunc));
  f->glDepthMask(depthMask);
  if (!withEdges) {
    done();
    return;
  }
  // The faces' depth as it was, for everything drawn after.
  const bool restored = copied && copyDepth(gl, m_depth, true, GL_DEPTH_BUFFER_BIT, why);
  if (restored) {
    note(QStringLiteral("at the faces' own depth"));
  } else if (copied) {
    note(QStringLiteral("with the faces' offset (%1)").arg(why));
  }
  // For the UI tests (mitcad#5450): the edges were compared with the faces
  // at their centre, logged when they first are again (not each frame).
  if (centre != m_notedCentre) {
    qDebug().noquote() << (centre ? QStringLiteral("View body edges against other bodies: at the lines' center")
                                  : QStringLiteral("View body edges against other bodies: at each fragment"));
  }
  m_notedCentre = centre;
  // For the UI tests (mitcad#5393): a selection's shadow of a body's edges
  // took part, logged when one first does again (not each frame).
  const bool coversNow = covers && restored;
  if (coversNow && !m_notedCovers) {
    qDebug().noquote() << QStringLiteral("View selected body edges against other bodies: at the faces' own depth");
  }
  m_notedCovers = coversNow;
  done();
}

bool BodyStencilFrame::copyDepth(const occ::handle<OpenGl_Context>& gl, DepthCopy& copy, bool back,
                                 unsigned int bits, QString& why) {
  OpenGl_GlCore11Fwd* f = gl->core11fwd;
  const GLint draw = drawnFramebuffer(gl);
  const int* viewport = gl->Viewport();
  const int x0 = std::max(0, viewport[0]);
  const int y0 = std::max(0, viewport[1]);
  const int x1 = viewport[0] + viewport[2];
  const int y1 = viewport[1] + viewport[3];
  if (x1 <= x0 || y1 <= y0) {
    why = QStringLiteral("the view has no area");
    return false;
  }
  const bool stencil = (bits & GL_STENCIL_BUFFER_BIT) != 0;
  const DepthFormat format = depthFormatOf(gl, draw);
  if (format.internal == 0 || (stencil && !format.stencil)) {
    why = QStringLiteral("the depth buffer's format is not one a copy can take");
    return false;
  }
  GLint samples = 0;
  f->glGetIntegerv(GL_SAMPLES, &samples);
  if (!back) {
    if (!makeCopy(gl, copy, format.internal, format.stencil, samples, x1, y1, why)) {
      return false;
    }
  } else if (copy.width == 0 || format.internal != copy.format || samples != copy.samples || x1 > copy.width ||
             y1 > copy.height) {
    // Nothing held, or not of the drawn framebuffer's format, samples and
    // size (a blit between them would fail).
    why = QStringLiteral("the depth buffer could not be put back");
    return false;
  }
  if (back && bits == GL_DEPTH_BUFFER_BIT && drawsDepthBack(gl) && drawDepth(gl, copy.texture, copy.samples)) {
    return true;
  }
  if (!blitCopy(gl, back ? copy.framebuffer : static_cast<unsigned int>(draw),
                back ? static_cast<unsigned int>(draw) : copy.framebuffer, bits)) {
    copy.failedFormat = copy.format;
    why = back ? QStringLiteral("the depth buffer could not be put back")
               : QStringLiteral("the depth buffer could not be copied");
    return false;
  }
  return true;
}

bool BodyStencilFrame::makeCopy(const occ::handle<OpenGl_Context>& gl, DepthCopy& copy, unsigned int format,
                                bool stencil, int samples, int width, int height, QString& why) {
  if (format == copy.failedFormat) {
    why = QStringLiteral("the depth buffer could not be copied");
    return false;
  }
  if (copy.framebuffer != 0 && width == copy.width && height == copy.height && samples == copy.samples &&
      format == copy.format) {
    return true;
  }
  OpenGl_GlCore11Fwd* f = gl->core11fwd;
  OpenGl_ArbFBO* fbo = gl->arbFBO;
  GLint draw = 0;
  GLint read = 0;
  f->glGetIntegerv(GL_DRAW_FRAMEBUFFER_BINDING, &draw);
  f->glGetIntegerv(GL_READ_FRAMEBUFFER_BINDING, &read);
  if (copy.framebuffer == 0) {
    fbo->glGenFramebuffers(1, &copy.framebuffer);
  }
  copy.width = 0;
  // Where the depth is put back by drawing it (mitcad#8086) the copy is a
  // texture, which that reads.
  GLenum pixels = 0;
  GLenum type = 0;
  const bool texture = drawsDepthBack(gl) && depthTextureLayout(format, pixels, type) &&
                       (samples == 0 || gl->core32 != nullptr);
  if (texture) {
    makeDepthTexture(gl, copy.texture, copy.target, samples, format, width, height, pixels, type);
  } else {
    if (copy.renderbuffer == 0) {
      fbo->glGenRenderbuffers(1, &copy.renderbuffer);
    }
    GLint renderbuffer = 0;
    f->glGetIntegerv(GL_RENDERBUFFER_BINDING, &renderbuffer);
    fbo->glBindRenderbuffer(GL_RENDERBUFFER, copy.renderbuffer);
    fbo->glRenderbufferStorageMultisample(GL_RENDERBUFFER, samples, format, width, height);
    fbo->glBindRenderbuffer(GL_RENDERBUFFER, static_cast<GLuint>(renderbuffer));
  }
  fbo->glBindFramebuffer(GL_FRAMEBUFFER, copy.framebuffer);
  fbo->glFramebufferRenderbuffer(GL_FRAMEBUFFER, GL_DEPTH_STENCIL_ATTACHMENT, GL_RENDERBUFFER, 0);
  const GLenum attachment = stencil ? GL_DEPTH_STENCIL_ATTACHMENT : GL_DEPTH_ATTACHMENT;
  if (texture) {
    fbo->glFramebufferTexture2D(GL_FRAMEBUFFER, attachment, copy.target, copy.texture, 0);
  } else {
    fbo->glFramebufferRenderbuffer(GL_FRAMEBUFFER, attachment, GL_RENDERBUFFER, copy.renderbuffer);
  }
  f->glDrawBuffer(GL_NONE);
  f->glReadBuffer(GL_NONE);
  const GLenum status = fbo->glCheckFramebufferStatus(GL_FRAMEBUFFER);
  fbo->glBindFramebuffer(GL_READ_FRAMEBUFFER, static_cast<GLuint>(read));
  fbo->glBindFramebuffer(GL_DRAW_FRAMEBUFFER, static_cast<GLuint>(draw));
  if (status != GL_FRAMEBUFFER_COMPLETE) {
    copy.failedFormat = format;
    why = QStringLiteral("the depth buffer could not be copied");
    return false;
  }
  copy.width = width;
  copy.height = height;
  copy.samples = samples;
  copy.format = format;
  return true;
}

bool BodyStencilFrame::drawsDepthBack(const occ::handle<OpenGl_Context>& gl) {
  if (!m_drawsDepthBack) {
#if defined(__linux__)
    constexpr bool onLinux = true;
#else
    constexpr bool onLinux = false;
#endif
    const QString asked = qEnvironmentVariable("MITCAD_VIEWPORT_DEPTH");
    const auto* version = reinterpret_cast<const char*>(gl->core11fwd->glGetString(GL_VERSION));
    const ViewportDepth way = viewportDepth(asked, QString::fromLatin1(version), onLinux);
    // The programs read a sample by its number: OpenGL 4.0, as the test at the
    // lines' centre.
    m_drawsDepthBack = way.drawn && gl->core20fwd != nullptr && gl->ShaderManager()->CanTestLineFacesDepth();
    // Every view has the same driver: once a session.
    static bool told = false;
    if (!told) {
      told = true;
      if (!way.knownValue) {
        qWarning().noquote() << QStringLiteral("Unknown MITCAD_VIEWPORT_DEPTH; keeping the default: %1").arg(asked);
      }
      if (way.drawn && !*m_drawsDepthBack) {
        qInfo().noquote() << QStringLiteral("Viewport depth put back by copying it: drawing it needs OpenGL 4.0");
      } else if (!way.line.isEmpty()) {
        qInfo().noquote() << way.line;
      }
    }
  }
  return *m_drawsDepthBack;
}

bool BodyStencilFrame::drawDepth(const occ::handle<OpenGl_Context>& gl, unsigned int texture, int samples) {
  const bool multisample = samples > 0;
  DepthProgram& way = m_depthPrograms[multisample ? 1 : 0];
  if (texture == 0 || way.failed) {
    return false;
  }
  OpenGl_GlCore11Fwd* f = gl->core11fwd;
  OpenGl_GlCore20* g = gl->core20fwd;
  if (way.program == 0) {
    way.program = makeDepthProgram(gl, multisample);
    if (way.program == 0) {
      way.failed = true;
      qWarning().noquote() << QStringLiteral("Viewport depth put back by copying it: the driver could not make the "
                                             "program that draws it");
      return false;
    }
    way.texture = g->glGetUniformLocation(way.program, "depthKept");
  }
  // Errors left from before are not this drawing's.
  for (int i = 0; i < 8 && f->glGetError() != GL_NO_ERROR; ++i) {
  }
  // OpenGL's own state is set and put back here, under OCCT's record of it.
  struct Switch {
    GLenum name;
    bool wanted;
    bool before;
  };
  Switch switches[] = {{GL_DEPTH_TEST, true, false},           {GL_MULTISAMPLE, true, false},
                       {GL_STENCIL_TEST, false, false},        {GL_CULL_FACE, false, false},
                       {GL_SCISSOR_TEST, false, false},        {GL_POLYGON_OFFSET_FILL, false, false},
                       {GL_DEPTH_CLAMP, false, false},         {GL_SAMPLE_ALPHA_TO_COVERAGE, false, false}};
  const auto set = [f](GLenum name, bool on) { on ? f->glEnable(name) : f->glDisable(name); };
  for (Switch& each : switches) {
    each.before = f->glIsEnabled(each.name) == GL_TRUE;
    set(each.name, each.wanted);
  }
  GLboolean depthMask = GL_TRUE;
  f->glGetBooleanv(GL_DEPTH_WRITEMASK, &depthMask);
  GLint depthFunc = GL_LEQUAL;
  f->glGetIntegerv(GL_DEPTH_FUNC, &depthFunc);
  GLint polygonMode[2] = {GL_FILL, GL_FILL};
  f->glGetIntegerv(GL_POLYGON_MODE, polygonMode);
  GLint program = 0;
  f->glGetIntegerv(GL_CURRENT_PROGRAM, &program);
  GLint active = GL_TEXTURE0;
  f->glGetIntegerv(GL_ACTIVE_TEXTURE, &active);
  const GLenum target = multisample ? GL_TEXTURE_2D_MULTISAMPLE : GL_TEXTURE_2D;
  const GLint unit = static_cast<GLint>(gl->ShaderManager()->LineFacesDepthTexUnit(multisample));
  gl->core15fwd->glActiveTexture(GL_TEXTURE0 + static_cast<GLenum>(unit));
  GLint bound = 0;
  f->glGetIntegerv(multisample ? GL_TEXTURE_BINDING_2D_MULTISAMPLE : GL_TEXTURE_BINDING_2D, &bound);
  f->glBindTexture(target, texture);
  const bool colors = gl->SetColorMask(false);
  f->glDepthMask(GL_TRUE);
  f->glDepthFunc(GL_ALWAYS);
  f->glPolygonMode(GL_FRONT_AND_BACK, GL_FILL);
  g->glUseProgram(way.program);
  g->glUniform1i(way.texture, unit);
  f->glDrawArrays(GL_TRIANGLES, 0, 3);
  const bool drawn = f->glGetError() == GL_NO_ERROR;
  g->glUseProgram(static_cast<GLuint>(program));
  f->glPolygonMode(GL_FRONT_AND_BACK, static_cast<GLenum>(polygonMode[0]));
  f->glDepthFunc(static_cast<GLenum>(depthFunc));
  f->glDepthMask(depthMask);
  gl->SetColorMask(colors);
  f->glBindTexture(target, static_cast<GLuint>(bound));
  gl->core15fwd->glActiveTexture(static_cast<GLenum>(active));
  for (const Switch& each : switches) {
    set(each.name, each.before);
  }
  if (!drawn) {
    way.failed = true;
    qWarning().noquote() << QStringLiteral("Viewport depth put back by copying it: drawing it failed");
  }
  return drawn;
}

bool BodyStencilFrame::blitCopy(const occ::handle<OpenGl_Context>& gl, unsigned int from, unsigned int to,
                                unsigned int bits) {
  OpenGl_GlCore11Fwd* f = gl->core11fwd;
  OpenGl_ArbFBO* fbo = gl->arbFBO;
  GLint draw = 0;
  GLint read = 0;
  f->glGetIntegerv(GL_DRAW_FRAMEBUFFER_BINDING, &draw);
  f->glGetIntegerv(GL_READ_FRAMEBUFFER_BINDING, &read);
  const int* viewport = gl->Viewport();
  const int x0 = std::max(0, viewport[0]);
  const int y0 = std::max(0, viewport[1]);
  const int x1 = viewport[0] + viewport[2];
  const int y1 = viewport[1] + viewport[3];
  // A blit honours the scissor test: off for it.
  const bool scissor = f->glIsEnabled(GL_SCISSOR_TEST) == GL_TRUE;
  if (scissor) {
    f->glDisable(GL_SCISSOR_TEST);
  }
  // Errors left from before are not this copy's.
  for (int i = 0; i < 8 && f->glGetError() != GL_NO_ERROR; ++i) {
  }
  fbo->glBindFramebuffer(GL_READ_FRAMEBUFFER, from);
  fbo->glBindFramebuffer(GL_DRAW_FRAMEBUFFER, to);
  gl->arbFBOBlit->glBlitFramebuffer(x0, y0, x1, y1, x0, y0, x1, y1, static_cast<GLbitfield>(bits), GL_NEAREST);
  const bool copied = f->glGetError() == GL_NO_ERROR;
  fbo->glBindFramebuffer(GL_READ_FRAMEBUFFER, static_cast<GLuint>(read));
  fbo->glBindFramebuffer(GL_DRAW_FRAMEBUFFER, static_cast<GLuint>(draw));
  if (scissor) {
    f->glEnable(GL_SCISSOR_TEST);
  }
  return copied;
}

void BodyStencilFrame::releaseCopy(OpenGl_Context* context, DepthCopy& copy) {
  if (context != nullptr && context->arbFBO != nullptr) {
    if (copy.framebuffer != 0) {
      context->arbFBO->glDeleteFramebuffers(1, &copy.framebuffer);
    }
    if (copy.renderbuffer != 0) {
      context->arbFBO->glDeleteRenderbuffers(1, &copy.renderbuffer);
    }
    if (copy.texture != 0) {
      context->core11fwd->glDeleteTextures(1, &copy.texture);
    }
  }
  copy.framebuffer = 0;
  copy.renderbuffer = 0;
  copy.texture = 0;
  copy.target = 0;
  copy.width = 0;
  copy.height = 0;
  copy.samples = -1;
  copy.format = 0;
}

bool BodyStencilFrame::canTestAtCentre(const occ::handle<OpenGl_Context>& gl) const {
  return gl->ShaderManager()->CanTestLineFacesDepth() && !m_centreProgramFailed && m_depth.width != 0 &&
         m_depth.format != m_centreFailedFormat;
}

bool BodyStencilFrame::copyFacesDepth(const occ::handle<OpenGl_Context>& gl) {
  OpenGl_GlCore11Fwd* f = gl->core11fwd;
  OpenGl_ArbFBO* fbo = gl->arbFBO;
  // The depth copy's size, samples and format: the drawn framebuffer's
  // (copyDepth made it for this frame).
  if (m_depth.width == 0 || m_depth.format == m_centreFailedFormat) {
    return false;
  }
  GLenum format = 0;
  GLenum type = 0;
  const bool multisample = m_depth.samples > 0;
  if (!depthTextureLayout(m_depth.format, format, type) || (multisample && gl->core32 == nullptr)) {
    m_centreFailedFormat = m_depth.format;
    note(QStringLiteral("at the faces' own depth, at each fragment (no texture of the depth buffer's format)"));
    return false;
  }
  const bool stencil = format == GL_DEPTH_STENCIL;
  GLint draw = 0;
  GLint read = 0;
  f->glGetIntegerv(GL_DRAW_FRAMEBUFFER_BINDING, &draw);
  f->glGetIntegerv(GL_READ_FRAMEBUFFER_BINDING, &read);
  const int* viewport = gl->Viewport();
  const int x0 = std::max(0, viewport[0]);
  const int y0 = std::max(0, viewport[1]);
  const int x1 = m_depth.width;
  const int y1 = m_depth.height;
  // Errors left from before are not this copy's.
  for (int i = 0; i < 8 && f->glGetError() != GL_NO_ERROR; ++i) {
  }
  const GLenum target = multisample ? GL_TEXTURE_2D_MULTISAMPLE : GL_TEXTURE_2D;
  if (x1 != m_centreWidth || y1 != m_centreHeight || m_depth.samples != m_centreSamples ||
      m_depth.format != m_centreFormat) {
    if (m_centre == 0) {
      fbo->glGenFramebuffers(1, &m_centre);
    }
    makeDepthTexture(gl, m_centreDepth, m_centreTarget, m_depth.samples, m_depth.format, x1, y1, format, type);
    fbo->glBindFramebuffer(GL_FRAMEBUFFER, m_centre);
    fbo->glFramebufferTexture2D(GL_FRAMEBUFFER, GL_DEPTH_STENCIL_ATTACHMENT, target, 0, 0);
    fbo->glFramebufferTexture2D(GL_FRAMEBUFFER, stencil ? GL_DEPTH_STENCIL_ATTACHMENT : GL_DEPTH_ATTACHMENT, target,
                                m_centreDepth, 0);
    f->glDrawBuffer(GL_NONE);
    f->glReadBuffer(GL_NONE);
    const GLenum status = fbo->glCheckFramebufferStatus(GL_FRAMEBUFFER);
    const bool made = f->glGetError() == GL_NO_ERROR && status == GL_FRAMEBUFFER_COMPLETE;
    fbo->glBindFramebuffer(GL_READ_FRAMEBUFFER, static_cast<GLuint>(read));
    fbo->glBindFramebuffer(GL_DRAW_FRAMEBUFFER, static_cast<GLuint>(draw));
    if (!made) {
      m_centreWidth = 0;
      m_centreFailedFormat = m_depth.format;
      note(QStringLiteral("at the faces' own depth, at each fragment (no texture of the depth buffer's format)"));
      return false;
    }
    m_centreWidth = x1;
    m_centreHeight = y1;
    m_centreSamples = m_depth.samples;
    m_centreFormat = m_depth.format;
  }
  // A blit honours the scissor test: off for it.
  const bool scissor = f->glIsEnabled(GL_SCISSOR_TEST) == GL_TRUE;
  if (scissor) {
    f->glDisable(GL_SCISSOR_TEST);
  }
  fbo->glBindFramebuffer(GL_READ_FRAMEBUFFER, static_cast<GLuint>(draw));
  fbo->glBindFramebuffer(GL_DRAW_FRAMEBUFFER, m_centre);
  // With the bodies' numbers, for the hovers' lines (mitcad#7106).
  const auto bits = static_cast<GLbitfield>(GL_DEPTH_BUFFER_BIT | (stencil ? GL_STENCIL_BUFFER_BIT : 0));
  gl->arbFBOBlit->glBlitFramebuffer(x0, y0, x1, y1, x0, y0, x1, y1, bits, GL_NEAREST);
  const bool copied = f->glGetError() == GL_NO_ERROR;
  fbo->glBindFramebuffer(GL_READ_FRAMEBUFFER, static_cast<GLuint>(read));
  fbo->glBindFramebuffer(GL_DRAW_FRAMEBUFFER, static_cast<GLuint>(draw));
  if (scissor) {
    f->glEnable(GL_SCISSOR_TEST);
  }
  if (!copied) {
    m_centreFailedFormat = m_depth.format;
    note(QStringLiteral("at the faces' own depth, at each fragment (the faces' depth could not be copied)"));
  }
  return copied;
}

bool BodyStencilFrame::testAtCentre(const occ::handle<OpenGl_Context>& gl, bool on, float steps, bool points,
                                    const NCollection_Vec3<float>& reach) {
  OpenGl_GlCore11Fwd* f = gl->core11fwd;
  const occ::handle<OpenGl_ShaderManager>& shaders = gl->ShaderManager();
  const bool multisample = m_centreTarget == GL_TEXTURE_2D_MULTISAMPLE;
  const GLenum unit = GL_TEXTURE0 + static_cast<GLenum>(shaders->LineFacesDepthTexUnit(multisample));
  GLint active = GL_TEXTURE0;
  f->glGetIntegerv(GL_ACTIVE_TEXTURE, &active);
  gl->core15fwd->glActiveTexture(unit);
  bool tested = true;
  if (on) {
    f->glGetIntegerv(multisample ? GL_TEXTURE_BINDING_2D_MULTISAMPLE : GL_TEXTURE_BINDING_2D, &m_centreUnitBefore);
    f->glBindTexture(m_centreTarget, m_centreDepth);
    // The depth buffer's step: OCCT's shader allows the rounding of the
    // depths it compares in steps of it (see BodyStencil.hpp).
    const int samples = multisample ? m_centreSamples : 0;
    const float step = steps * depthStep(m_centreFormat);
    shaders->SetLineFacesDepth(samples, step, points && !m_pointProgramFailed, reach);
    // OCCT's plain line program with the test, made and bound once here:
    // where the driver cannot make it (it is not bound), the edges would
    // be drawn with no program and no test, so the test is left off.
    tested = !m_centreProgramFailed &&
             shaders->BindLineProgram(occ::handle<OpenGl_TextureSet>(), Aspect_TOL_SOLID,
                                      Graphic3d_TypeOfShadingModel_Unlit, Graphic3d_AlphaMode_Opaque, false,
                                      occ::handle<OpenGl_ShaderProgram>());
    if (!tested) {
      if (!m_centreProgramFailed) {
        m_centreProgramFailed = true;
        note(QStringLiteral("at the faces' own depth, at each fragment (the driver could not make the line program)"));
      }
      on = false;
    } else if (points && !m_pointProgramFailed &&
               !shaders->BindMarkerProgram(occ::handle<OpenGl_TextureSet>(), Graphic3d_TypeOfShadingModel_Unlit,
                                           Graphic3d_AlphaMode_Opaque, false, occ::handle<OpenGl_ShaderProgram>())) {
      // As the line program, for the markers (mitcad#7897): without theirs
      // they are drawn as before, the lines still tested.
      m_pointProgramFailed = true;
      shaders->SetLineFacesDepth(samples, step, false, reach);
    }
  }
  if (!on) {
    shaders->SetLineFacesDepth(-1, 0.0f);
    f->glBindTexture(m_centreTarget, static_cast<GLuint>(m_centreUnitBefore));
  }
  gl->core15fwd->glActiveTexture(static_cast<GLenum>(active));
  return tested;
}

void BodyStencilFrame::releaseCentre(OpenGl_Context* context) {
  if (context != nullptr && context->arbFBO != nullptr && m_centre != 0) {
    context->arbFBO->glDeleteFramebuffers(1, &m_centre);
  }
  if (context != nullptr && m_centreDepth != 0) {
    context->core11fwd->glDeleteTextures(1, &m_centreDepth);
  }
  m_centre = 0;
  m_centreDepth = 0;
  m_centreWidth = 0;
  m_centreHeight = 0;
  m_centreSamples = -1;
  m_centreFormat = 0;
  m_centreTarget = 0;
  m_centreProgramFailed = false;
}

unsigned int BodyStencilFrame::seenDepth(const occ::handle<OpenGl_Context>& gl) {
  GLenum pixels = 0;
  GLenum type = 0;
  if (m_depth.width == 0 || m_depth.format == m_seen.failedFormat ||
      !depthTextureLayout(m_depth.format, pixels, type)) {
    return 0;
  }
  OpenGl_ArbFBO* fbo = gl->arbFBO;
  if (m_seen.width != m_depth.width || m_seen.height != m_depth.height || m_seen.format != m_depth.format) {
    makeDepthTexture(gl, m_seen.texture, m_seen.target, 0, m_depth.format, m_depth.width, m_depth.height, pixels, type);
    GLint draw = 0;
    GLint read = 0;
    gl->core11fwd->glGetIntegerv(GL_DRAW_FRAMEBUFFER_BINDING, &draw);
    gl->core11fwd->glGetIntegerv(GL_READ_FRAMEBUFFER_BINDING, &read);
    if (m_seen.framebuffer == 0) {
      fbo->glGenFramebuffers(1, &m_seen.framebuffer);
    }
    fbo->glBindFramebuffer(GL_FRAMEBUFFER, m_seen.framebuffer);
    fbo->glFramebufferTexture2D(GL_FRAMEBUFFER, GL_DEPTH_STENCIL_ATTACHMENT, GL_TEXTURE_2D, 0, 0);
    fbo->glFramebufferTexture2D(GL_FRAMEBUFFER,
                                pixels == GL_DEPTH_STENCIL ? GL_DEPTH_STENCIL_ATTACHMENT : GL_DEPTH_ATTACHMENT,
                                GL_TEXTURE_2D, m_seen.texture, 0);
    gl->core11fwd->glDrawBuffer(GL_NONE);
    gl->core11fwd->glReadBuffer(GL_NONE);
    const GLenum status = fbo->glCheckFramebufferStatus(GL_FRAMEBUFFER);
    fbo->glBindFramebuffer(GL_READ_FRAMEBUFFER, static_cast<GLuint>(read));
    fbo->glBindFramebuffer(GL_DRAW_FRAMEBUFFER, static_cast<GLuint>(draw));
    if (status != GL_FRAMEBUFFER_COMPLETE) {
      m_seen.width = 0;
      m_seen.failedFormat = m_depth.format;
      return 0;
    }
    m_seen.width = m_depth.width;
    m_seen.height = m_depth.height;
    m_seen.samples = 0;
    m_seen.format = m_depth.format;
  }
  // From a framebuffer with samples: one of each pixel's.
  if (!blitCopy(gl, static_cast<unsigned int>(drawnFramebuffer(gl)), m_seen.framebuffer, GL_DEPTH_BUFFER_BIT)) {
    m_seen.failedFormat = m_depth.format;
    return 0;
  }
  return m_seen.texture;
}

void BodyStencilFrame::drawOcclusion(const occ::handle<OpenGl_Workspace>& workspace) {
  if (workspace->View()->Camera()->IsStereo()) {
    m_effects.noteOcclusion(QStringLiteral("not drawn in a stereo picture"));
    return;
  }
  const unsigned int depth = seenDepth(workspace->GetGlContext());
  if (depth == 0) {
    m_effects.noteOcclusion(QStringLiteral("not drawn, the driver cannot copy the faces' depth"));
    return;
  }
  m_effects.drawOcclusion(workspace, depth, m_seen.width, m_seen.height);
}

void BodyStencilFrame::release(OpenGl_Context* context) {
  releaseCopy(context, m_depth);
  releaseCopy(context, m_kept);
  releaseCopy(context, m_highlightDepth);
  releaseCopy(context, m_own);
  releaseCopy(context, m_marks);
  releaseCopy(context, m_seen);
  m_effects.release(context);
  releaseCentre(context);
  for (DepthProgram& way : m_depthPrograms) {
    if (context != nullptr && context->core20fwd != nullptr && way.program != 0) {
      context->core20fwd->glDeleteProgram(way.program);
    }
    way = DepthProgram();
  }
  m_drawsDepthBack.reset();
  m_keptSerial = 0;
  m_keptView = nullptr;
  m_ownSerial = 0;
  m_ownView = nullptr;
}

void BodyStencilFrame::keepForHighlights(bool keep, float lineWidth) {
  if (!keep) {
    // Logged again when a highlight next takes part.
    m_notedHighlights.clear();
  }
  m_keepWanted = keep;
  m_keptLineWidth = lineWidth;
}

float BodyStencilFrame::highlightFactor(float lineWidth) {
  return kOtherFactor - kHighlightReach * std::max(0.0f, lineWidth - 1.0f);
}

bool BodyStencilFrame::beginHighlights(const occ::handle<OpenGl_Workspace>& workspace) {
  const unsigned int pass = BodyStencilView::pass();
  if (pass == 0) {
    return false;
  }
  if (pass == m_highlightPass) {
    return m_highlightOpen && m_highlightUsable;
  }
  // The first highlight of a redraw of the immediate layers: what an
  // earlier one listed (its finisher not drawn) is dropped.
  m_highlightPass = pass;
  m_highlightOpen = true;
  m_highlightUsable = false;
  m_highlights.clear();
  if (!m_keepWanted) {
    return false;
  }
  // Kept by this view's last full redraw (the frame under these layers),
  // or nothing: an older copy is not this frame's.
  const auto* view = dynamic_cast<const BodyStencilView*>(workspace->View());
  if (view == nullptr || m_keptSerial == 0 || m_keptView != static_cast<const void*>(workspace->View()) ||
      view->lastFullRedraw() != m_keptSerial) {
    noteHighlights(QStringLiteral("with the faces' offset (the frame under them kept no depth)"));
    return false;
  }
  const occ::handle<OpenGl_Context>& gl = workspace->GetGlContext();
  if (gl->arbFBO == nullptr || gl->arbFBOBlit == nullptr) {
    noteHighlights(QStringLiteral("with the faces' offset (the driver cannot copy a depth buffer)"));
    return false;
  }
  // The bodies' numbers where their faces are the nearest, which OCCT's
  // copy of the frame for these layers leaves out.
  QString why;
  if (!copyDepth(gl, m_kept, true, GL_STENCIL_BUFFER_BIT, why)) {
    noteHighlights(QStringLiteral("with the faces' offset (%1)").arg(why));
    return false;
  }
  m_highlightUsable = true;
  return true;
}

void BodyStencilFrame::drawnHighlight(const BodyStencilPart* part) {
  if (!m_highlightOpen || part->notedHighlight == m_highlightPass) {
    return;
  }
  part->notedHighlight = m_highlightPass;
  m_highlights.push_back(part);
}

void BodyStencilFrame::finishHighlights(const occ::handle<OpenGl_Workspace>& workspace) {
  if (!m_highlightOpen) {
    return;
  }
  m_highlightOpen = false;
  const occ::handle<OpenGl_Context>& gl = workspace->GetGlContext();
  const auto done = [this] { m_highlights.clear(); };
  // Only the pass under way's: its structures are drawn in this redraw.
  if (m_highlightPass != BodyStencilView::pass() || !m_highlightUsable || m_highlights.empty() ||
      !gl->ColorMask()) {
    done();
    return;
  }
  OpenGl_GlCore11Fwd* f = gl->core11fwd;
  GLint depthFunc = GL_LEQUAL;
  f->glGetIntegerv(GL_DEPTH_FUNC, &depthFunc);
  // Their depth aside, the kept one in its place: the faces brought nearer
  // for their widest line (highlightFactor). Where it cannot be, the rest of their lines meet
  // the faces with the offset, as before.
  QString why;
  const bool saved = copyDepth(gl, m_highlightDepth, false, GL_DEPTH_BUFFER_BIT, why);
  const bool swapped = saved && copyDepth(gl, m_kept, true, GL_DEPTH_BUFFER_BIT, why);
  // Their lines where another body's face is the nearest, or none, in
  // front of that depth or at it (over their body's edges drawn there).
  f->glEnable(GL_STENCIL_TEST);
  f->glStencilMask(0x00);
  f->glStencilOp(GL_KEEP, GL_KEEP, GL_KEEP);
  f->glDepthFunc(swapped ? static_cast<GLenum>(GL_LEQUAL) : static_cast<GLenum>(depthFunc));
  for (const BodyStencilPart* part : m_highlights) {
    f->glStencilFunc(GL_NOTEQUAL, static_cast<GLint>(part->id()), 0xFF);
    part->renderPlain(workspace);
  }
  f->glDisable(GL_STENCIL_TEST);
  f->glStencilMask(0xFF);
  f->glDepthFunc(static_cast<GLenum>(depthFunc));
  // Their own depth as it was, for the layers drawn after.
  const bool restored = saved && copyDepth(gl, m_highlightDepth, true, GL_DEPTH_BUFFER_BIT, why);
  if (swapped && restored) {
    noteHighlights(QStringLiteral("at the faces' own depth"));
  } else {
    noteHighlights(QStringLiteral("with the faces' offset (%1)").arg(why));
  }
  done();
}

void BodyStencilFrame::newHover() {
  m_notedHoverFills.clear();
  m_notedHoverLines.clear();
}

bool BodyStencilFrame::drawHoverLines(const occ::handle<OpenGl_Workspace>& workspace, const BodyStencilPart* part) {
  const unsigned int pass = BodyStencilView::pass();
  if (pass == 0) {
    return false;
  }
  const occ::handle<OpenGl_Context>& gl = workspace->GetGlContext();
  if (pass != m_hoverPass) {
    // The first hover of this redraw: the bodies' numbers, which OCCT's copy
    // of the frame for these layers leaves out (the highlights copy the
    // same ones).
    m_hoverPass = pass;
    m_hoverNumbered = false;
    QString why;
    if (ownDepthKept(workspace, why)) {
      if (m_ownInTexture) {
        m_hoverNumbered = putOwnNumbers(gl, why);
      } else {
        why = QStringLiteral("no test at the lines' center");
      }
    }
    if (!m_hoverNumbered) {
      noteHoverLines(QStringLiteral("with the faces' offset (%1)").arg(why));
    }
  }
  if (!m_hoverNumbered) {
    return false;
  }
  const GLint id = static_cast<GLint>(part->id());
  if (id == 0) {
    // On no body: as what it is a hover of is drawn (drawFreeLines). Not in
    // two parts by the bodies' numbers: a point's marker is hidden whole, and
    // the part of it beside the body in front of it would stay (mitcad#7897).
    const bool centre = testAtCentre(gl, true, kPlaneSteps, true, freeReach(*workspace->View()->Camera()));
    part->renderPlain(workspace);
    if (centre) {
      testAtCentre(gl, false);
    }
    noteHoverLines(centre ? freeLinesTested()
                          : QStringLiteral("with the faces' offset (no test at the lines' center)"));
    return true;
  }
  // On its own body as before, against the faces' depth with the offset;
  // elsewhere against that and, at the lines' centre, the faces' own.
  OpenGl_GlCore11Fwd* f = gl->core11fwd;
  f->glEnable(GL_STENCIL_TEST);
  f->glStencilMask(0x00);
  f->glStencilOp(GL_KEEP, GL_KEEP, GL_KEEP);
  f->glStencilFunc(GL_EQUAL, id, 0xFF);
  part->renderPlain(workspace);
  const bool centre = testAtCentre(gl, true);
  f->glStencilFunc(GL_NOTEQUAL, id, 0xFF);
  part->renderPlain(workspace);
  if (centre) {
    testAtCentre(gl, false);
  }
  f->glDisable(GL_STENCIL_TEST);
  f->glStencilMask(0xFF);
  noteHoverLines(centre ? QStringLiteral("at the faces' own depth")
                        : QStringLiteral("with the faces' offset (no test at the lines' center)"));
  return true;
}

BodyStencilFrame::Allowance BodyStencilFrame::allowance(const occ::handle<OpenGl_Workspace>& workspace,
                                                        const BodyStencilPart& part, double mm) const {
  Allowance allowed;
  const occ::handle<Graphic3d_Camera>& camera = workspace->View()->Camera();
  const int* viewport = workspace->GetGlContext()->Viewport();
  const double range = camera->ZFar() - camera->ZNear();
  if (!(mm > 0.0) || viewport[3] <= 0 || !(range > 0.0)) {
    return allowed;
  }
  // Where the part is nearest to the eye: in perspective a millimetre is the
  // most pixels and depth steps there.
  const double distance = part.nearestTo(*camera);
  const double perPixel = std::abs(camera->ViewDimensions(distance).Y()) / viewport[3];
  const double depth = camera->IsOrthographic()
                           ? 1.0 / range
                           : camera->ZNear() * camera->ZFar() / (range * distance * distance);
  if (perPixel > 0.0) {
    // OpenGL's slope is the larger of the two along the axes, down to the
    // whole one over the root of two.
    allowed.factor = static_cast<float>(std::sqrt(2.0) * mm / perPixel);
  }
  allowed.steps = static_cast<float>(mm * depth / static_cast<double>(depthStep(m_depth.format)));
  return allowed;
}

NCollection_Vec3<float> BodyStencilFrame::freeReach(const Graphic3d_Camera& camera) {
  constexpr double mm = kLineReach * kBodyMeshDeviation;
  const double nearest = camera.ZNear();
  const double farthest = camera.ZFar();
  const double range = farthest - nearest;
  if (!(range > 0.0)) {
    return NCollection_Vec3<float>(0.0f);
  }
  if (camera.IsOrthographic()) {
    return NCollection_Vec3<float>(static_cast<float>(mm / range), 0.0f, 0.0f);
  }
  // At the distance d the window depth z is far / range * (1 - near / d), and
  // a millimetre changes it by near * far / (range * d * d).
  return NCollection_Vec3<float>(0.0f, static_cast<float>(farthest / range),
                                 static_cast<float>(mm * range / (nearest * farthest)));
}

bool BodyStencilFrame::drawFreeLines(const occ::handle<OpenGl_Workspace>& workspace, const BodyStencilPart* part) {
  if (BodyStencilView::pass() == 0) {
    return false;
  }
  const occ::handle<OpenGl_Context>& gl = workspace->GetGlContext();
  QString why;
  bool tested = ownDepthKept(workspace, why) && ownDepthFits(gl, why);
  if (tested && !m_ownInTexture) {
    tested = false;
    why = QStringLiteral("no test at the lines' center");
  }
  if (tested) {
    tested = testAtCentre(gl, true, kPlaneSteps, true, freeReach(*workspace->View()->Camera()));
    if (!tested) {
      why = QStringLiteral("no test at the lines' center");
    }
  }
  if (!tested) {
    noteFreeLines(QStringLiteral("with the faces' offset (%1)").arg(why));
    return false;
  }
  part->renderPlain(workspace);
  testAtCentre(gl, false);
  noteFreeLines(freeLinesTested());
  return true;
}

QString BodyStencilFrame::freeLinesTested() const {
  return m_pointProgramFailed ? QStringLiteral("at the faces' own depth, points with the faces' offset (the driver "
                                               "could not make the point program)")
                              : QStringLiteral("at the faces' own depth");
}

void BodyStencilFrame::noteFill(const BodyStencilPart* part) {
  const unsigned int pass = BodyStencilView::pass();
  if (pass == 0) {
    return;
  }
  // A new redraw's first fill, or the first in the immediate layers after a
  // full redraw drew the selection's: those are done with.
  if (pass != m_fillPass || m_fillsTried) {
    m_fills.clear();
    m_fillPass = pass;
    m_fillsTried = false;
    m_fillsMarked = false;
    m_fillRound.reset();
  }
  part->notedFill = pass;
  m_fills.push_back(part);
}

bool BodyStencilFrame::fillsMarked(const occ::handle<OpenGl_Workspace>& workspace, const BodyStencilPart* part) {
  // Only what this redraw listed: a structure of an earlier one may be gone.
  if (BodyStencilView::pass() == 0 || m_fillPass != BodyStencilView::pass() || part->notedFill != m_fillPass) {
    return false;
  }
  if (!m_fillsTried) {
    m_fillsTried = true;
    m_fillsMarked = true;
    giveMarks();
  }
  if (m_fillsMarked && m_fillRound != part->fillRound) {
    m_fillsMarked = markFills(workspace, part->fillRound);
    m_fillRound = part->fillRound;
  }
  return m_fillsMarked;
}

void BodyStencilFrame::giveMarks() {
  // The fills over the bodies' faces in the first round, by a number or a
  // bit of their own; what lies on no body in the rounds after it, by its
  // group (mitcad#7107).
  unsigned int next = 0;
  std::unordered_map<int, unsigned int> groups;
  for (const BodyStencilPart* fill : m_fills) {
    if (const int group = fill->freeGroup(); group != 0) {
      const unsigned int at = groups.emplace(group, static_cast<unsigned int>(groups.size())).first->second;
      fill->fillRound = 1 + at / kFreeGroups;
      fill->fillMark = static_cast<std::uint8_t>(1u << (at % kFreeGroups));
      fill->fillMask = fill->fillMark;
      continue;
    }
    const std::uint8_t bit = fill->ownMark();
    fill->fillRound = 0;
    fill->fillMask = bit != 0 ? bit : kFillMarks;
    fill->fillMark = bit != 0 ? bit : static_cast<std::uint8_t>(1 + next++ % kFillMarks);
  }
}

bool BodyStencilFrame::markFills(const occ::handle<OpenGl_Workspace>& workspace, unsigned int round) {
  QString why;
  if (!ownDepthKept(workspace, why)) {
    noteFills(QStringLiteral("with the faces' offset (%1)").arg(why));
    return false;
  }
  const occ::handle<OpenGl_Context>& gl = workspace->GetGlContext();
  OpenGl_GlCore11Fwd* f = gl->core11fwd;
  // In a framebuffer of their own, with a copy of the faces' own depth; the
  // view's depth stays as the frame left it, and only the marks go into its
  // stencil (mitcad#7913, see BodyStencil.hpp).
  bool marked = ownDepthForMarks(gl, why);
  if (marked) {
    GLboolean depthMask = GL_TRUE;
    f->glGetBooleanv(GL_DEPTH_WRITEMASK, &depthMask);
    GLint depthFunc = GL_LEQUAL;
    f->glGetIntegerv(GL_DEPTH_FUNC, &depthFunc);
    const GLint drawnInto = drawnFramebuffer(gl);
    gl->arbFBO->glBindFramebuffer(GL_DRAW_FRAMEBUFFER, m_marks.framebuffer);
    f->glStencilMask(0xFF);
    f->glClearStencil(0);
    f->glClear(GL_STENCIL_BUFFER_BIT);
    f->glEnable(GL_STENCIL_TEST);
    f->glStencilOp(GL_KEEP, GL_KEEP, GL_REPLACE);
    f->glDepthFunc(GL_LEQUAL);
    const bool colors = gl->SetColorMask(false);
    // First those with a bit of their own, which hide nothing. OCCT's pass of
    // the see-through parts writes no depth: on for the others.
    for (const bool own : {true, false}) {
      f->glDepthMask(own ? GL_FALSE : GL_TRUE);
      for (const BodyStencilPart* fill : m_fills) {
        if (fill->fillRound != round || (fill->ownMark() != 0 || fill->freeGroup() != 0) != own) {
          continue;
        }
        const Allowance apart = allowance(workspace, *fill, fill->meshDeviation());
        f->glStencilMask(fill->fillMask);
        f->glStencilFunc(GL_ALWAYS, static_cast<GLint>(fill->fillMark), 0xFF);
        gl->SetPolygonOffset(fill->facesOffset());
        f->glPolygonOffset(kCentreFactor - kHighlightLift - apart.factor,
                           kOtherUnits - kHighlightUnits - apart.steps);
        fill->renderPlain(workspace);
      }
    }
    f->glStencilMask(0xFF);
    const Graphic3d_PolygonOffset applied = gl->PolygonOffset();
    f->glPolygonOffset(applied.Factor, applied.Units);
    gl->SetColorMask(colors);
    f->glDisable(GL_STENCIL_TEST);
    f->glDepthFunc(static_cast<GLenum>(depthFunc));
    f->glDepthMask(depthMask);
    gl->arbFBO->glBindFramebuffer(GL_DRAW_FRAMEBUFFER, static_cast<GLuint>(drawnInto));
    // Over the bodies' numbers, which are done with: the finish kept them for
    // the highlights, which copy them back for each redraw.
    marked = blitCopy(gl, m_marks.framebuffer, static_cast<unsigned int>(drawnInto), GL_STENCIL_BUFFER_BIT);
    if (!marked) {
      m_marks.failedFormat = m_marks.format;
      why = QStringLiteral("the marks could not be copied");
    }
  }
  noteFills(marked ? QStringLiteral("at the faces' own depth")
                   : QStringLiteral("with the faces' offset (%1)").arg(why));
  return marked;
}

void BodyStencilFrame::noteFills(const QString& state) {
  bool hover = false;
  bool onNoBody = false;
  bool other = false;
  for (const BodyStencilPart* fill : m_fills) {
    const BodyStencilPart::Role role = fill->role();
    (role == BodyStencilPart::Role::Hover  ? hover
     : role == BodyStencilPart::Role::Free ? onNoBody
                                           : other) = true;
  }
  // For the UI tests (mitcad#7104): how the fills over a body's faces meet
  // the other bodies' faces; a hover's faces apart (mitcad#7106).
  if (m_lighter) {
    return;
  }
  if (other && state != m_notedFills) {
    m_notedFills = state;
    qDebug().noquote() << QStringLiteral("View fills against other bodies: %1").arg(state);
  }
  if (hover && state != m_notedHoverFills) {
    m_notedHoverFills = state;
    qDebug().noquote() << QStringLiteral("View hover fills against other bodies: %1").arg(state);
  }
  if (onNoBody && state != m_notedFreeFills) { // sketches', planes' and previews' (mitcad#7107)
    m_notedFreeFills = state;
    qDebug().noquote() << QStringLiteral("View sketch and preview fills against bodies: %1").arg(state);
  }
}

void BodyStencilFrame::noteFreeLines(const QString& state) {
  if (m_lighter || state == m_notedFreeLines) {
    return;
  }
  m_notedFreeLines = state;
  // For the UI tests (mitcad#7107): how the lines of sketches, planes and
  // previews meet the bodies' faces.
  qDebug().noquote() << QStringLiteral("View sketch and preview lines against bodies: %1").arg(state);
}

void BodyStencilFrame::noteFaces(const QString& state) {
  if (state == m_notedFaces) {
    return;
  }
  m_notedFaces = state;
  // For the UI tests (mitcad#7106): by which depth the bodies' faces hide
  // one another.
  qDebug().noquote() << QStringLiteral("View body faces against other bodies: %1").arg(state);
}

void BodyStencilFrame::noteHoverLines(const QString& state) {
  if (m_lighter || state == m_notedHoverLines) {
    return;
  }
  m_notedHoverLines = state;
  // For the UI tests (mitcad#7106): how a hover's lines meet the bodies'
  // faces.
  qDebug().noquote() << QStringLiteral("View hover lines against other bodies: %1").arg(state);
}

void BodyStencilFrame::noteHighlights(const QString& state) {
  if (m_lighter || state == m_notedHighlights) {
    return;
  }
  m_notedHighlights = state;
  // For the UI tests (mitcad#5399): how a highlight's lines meet the other
  // bodies' faces.
  qDebug().noquote() << QStringLiteral("View highlight lines against other bodies: %1").arg(state);
}

void BodyStencilFrame::note(const QString& state) {
  if (state == m_noted) {
    return;
  }
  m_noted = state;
  // For the UI tests (mitcad#5232): how the edges meet the other bodies'
  // faces.
  qDebug().noquote() << QStringLiteral("View body edges against other bodies: %1").arg(state);
}

void BodyStencilStructure::setRole(Role role, std::uint8_t id, const Graphic3d_PolygonOffset& facesOffset,
                                   const std::shared_ptr<BodyStencilFrame>& frame, bool fillsFaces) {
  m_role = role;
  m_fillsFaces = fillsFaces;
  m_id = id;
  m_facesOffset = facesOffset;
  m_frame = role == Role::None ? nullptr : frame;
}

void BodyStencilStructure::setFree(int group, double meshDeviation, const std::shared_ptr<BodyStencilFrame>& frame) {
  m_role = Role::Free;
  m_fillsFaces = group != 0;
  m_id = 0;
  m_group = group;
  m_meshDeviation = meshDeviation;
  m_frame = frame;
}

void BodyStencilPart::renderInFrame(const Graphic3d_CStructure& structure, BodyStencilFrame* frame,
                                    const occ::handle<OpenGl_Workspace>& workspace) const {
  const occ::handle<OpenGl_Context>& gl = workspace->GetGlContext();
  const Role part = role();
  // A frame without the bodies' edges (mitcad#7385); a selection's shadow of
  // them is still drawn.
  if ((part == Role::HiddenEdges || (part == Role::Edges && !coversEdges())) && frame != nullptr &&
      frame->motionLook() == MotionLook::NoEdges && BodyStencilView::fullRedraw() != 0) {
    return;
  }
  if (fillsFaces() && frame != nullptr && structure.IsVisible() && gl->ColorMask()) {
    // A fill over its body's faces (mitcad#7104): listed in OCCT's pass of
    // the opaque parts, in which none of it is drawn (but a highlight's
    // lines, below), and drawn in the pass of the see-through ones where it
    // is in sight by the faces' own depth.
    if ((workspace->RenderFilter() & OpenGl_RenderFilter_TransparentOnly) == 0) {
      frame->noteFill(this);
    } else if (frame->fillsMarked(workspace, this)) {
      OpenGl_GlCore11Fwd* f = gl->core11fwd;
      f->glEnable(GL_STENCIL_TEST);
      f->glStencilMask(0x00);
      f->glStencilFunc(GL_EQUAL, static_cast<GLint>(fillMark), fillMask);
      f->glStencilOp(GL_KEEP, GL_KEEP, GL_KEEP);
      renderPlain(workspace);
      f->glDisable(GL_STENCIL_TEST);
      f->glStencilMask(0xFF);
      return;
    }
  }
  if (part == Role::Fill) {
    renderPlain(workspace);
    return;
  }
  if (part == Role::Free) {
    // On no body (mitcad#7107): its lines, see-through ones (a halo's) in
    // OCCT's pass of those; its see-through faces where no depth is kept for
    // them as OCCT draws them.
    const bool seeThrough = (workspace->RenderFilter() & OpenGl_RenderFilter_TransparentOnly) != 0;
    if (frame == nullptr || !structure.IsVisible() || (seeThrough && freeGroup() != 0) || !gl->ColorMask() ||
        !frame->drawFreeLines(workspace, this)) {
      renderPlain(workspace);
    }
    return;
  }
  if (part == Role::Hover) {
    // A hover's lines in the immediate layers (mitcad#7106); its see-through
    // faces where no depth is kept for them as OCCT draws them.
    if (frame == nullptr || !structure.IsVisible() ||
        (workspace->RenderFilter() & OpenGl_RenderFilter_TransparentOnly) != 0 || !gl->ColorMask() ||
        !frame->drawHoverLines(workspace, this)) {
      renderPlain(workspace);
    }
    return;
  }
  if (part == Role::Highlight) {
    // A highlight's lines in the immediate layers (mitcad#5399): where its
    // body's faces are the nearest; the rest by the highlights' finisher.
    // Its see-through faces as OCCT draws them (OCCT draws no lines in
    // that pass).
    if (frame == nullptr || !structure.IsVisible() ||
        (workspace->RenderFilter() & OpenGl_RenderFilter_TransparentOnly) != 0 || !gl->ColorMask() ||
        !frame->beginHighlights(workspace)) {
      renderPlain(workspace);
      return;
    }
    OpenGl_GlCore11Fwd* f = gl->core11fwd;
    f->glEnable(GL_STENCIL_TEST);
    f->glStencilMask(0x00);
    f->glStencilFunc(GL_EQUAL, static_cast<GLint>(id()), 0xFF);
    f->glStencilOp(GL_KEEP, GL_KEEP, GL_KEEP);
    renderPlain(workspace);
    f->glDisable(GL_STENCIL_TEST);
    f->glStencilMask(0xFF);
    frame->drawnHighlight(this);
    return;
  }
  // The first pass only: not OCCT's pass of the see-through parts, nor one
  // that draws no colours (a depth or shadow pass).
  if (part == Role::None || frame == nullptr || !structure.IsVisible() ||
      (workspace->RenderFilter() & OpenGl_RenderFilter_TransparentOnly) != 0 || !gl->ColorMask() ||
      part == Role::HiddenEdges || !frame->isOpen()) {
    if (part != Role::None && frame != nullptr && structure.IsVisible() && gl->ColorMask() &&
        (workspace->RenderFilter() & OpenGl_RenderFilter_TransparentOnly) == 0 &&
        BodyStencilView::fullRedraw() != 0) {
      frame->countPlain(part == Role::Faces);
    }
    renderPlain(workspace);
    return;
  }
  if (part == Role::Faces && frame->hasDrawn(this)) {
    return; // before the rest of their layer (mitcad#7106)
  }
  OpenGl_GlCore11Fwd* f = gl->core11fwd;
  f->glEnable(GL_STENCIL_TEST);
  if (part == Role::Faces) {
    // Its number where its faces are the nearest with their offset: the
    // depth could not be copied, or it is in a layer of its own.
    f->glStencilMask(0xFF);
    f->glStencilFunc(GL_ALWAYS, static_cast<GLint>(id()), 0xFF);
    f->glStencilOp(GL_KEEP, GL_KEEP, GL_REPLACE);
  } else {
    // Its edges where its own faces are the nearest.
    f->glStencilMask(0x00);
    f->glStencilFunc(GL_EQUAL, static_cast<GLint>(id()), 0xFF);
    f->glStencilOp(GL_KEEP, GL_KEEP, GL_KEEP);
  }
  renderPlain(workspace);
  f->glDisable(GL_STENCIL_TEST);
  f->glStencilMask(0xFF);
  frame->drawn(this, part == Role::Edges);
}

namespace {
// Before any structure of a full redraw is drawn: the bodies' faces of its
// layer first (mitcad#7106, BodyStencilFrame::drawLayerFaces).
void drawFacesBefore(const Graphic3d_CStructure& structure, const occ::handle<OpenGl_Workspace>& workspace) {
  const bool opaque = (workspace->RenderFilter() & OpenGl_RenderFilter_TransparentOnly) == 0;
  if (BodyStencilView::fullRedraw() == 0 || !opaque || !workspace->GetGlContext()->ColorMask()) {
    return;
  }
  if (BodyStencilFrame* frame = BodyStencilView::drawnFrame(); frame != nullptr) {
    frame->drawLayerFaces(workspace, structure.ZLayer());
  }
}

// The polygon offset a structure's faces are drawn with: that of the aspect
// set for its first triangles (an instanced copy's in the structure it
// draws); OCCT's default without any.
Graphic3d_PolygonOffset facesOffsetOf(const OpenGl_Structure& structure) {
  const OpenGl_Structure& drawn =
      structure.InstancedStructure() != nullptr ? *structure.InstancedStructure() : structure;
  for (NCollection_Sequence<occ::handle<Graphic3d_Group>>::Iterator it(drawn.Groups()); it.More(); it.Next()) {
    const auto* group = dynamic_cast<const OpenGl_Group*>(it.Value().get());
    if (group == nullptr) {
      continue;
    }
    const OpenGl_Aspects* aspects = group->GlAspects();
    for (const OpenGl_ElementNode* node = group->FirstNode(); node != nullptr; node = node->next) {
      if (const auto* set = dynamic_cast<const OpenGl_Aspects*>(node->elem); set != nullptr) {
        aspects = set;
      } else if (node->elem->IsFillDrawMode() && aspects != nullptr && !aspects->Aspect().IsNull()) {
        return aspects->Aspect()->PolygonOffset();
      }
    }
  }
  return Graphic3d_PolygonOffset();
}
} // namespace

double BodyStencilPart::nearestTo(const Graphic3d_Camera& camera) const { return camera.Distance(); }

double BodyStencilStructure::nearestTo(const Graphic3d_Camera& camera) const {
  const Graphic3d_BndBox3d& box = BoundingBox();
  if (!box.IsValid() || !TransformPersistence().IsNull()) {
    return camera.Distance(); // none, or placed for each frame
  }
  const gp_Pnt eye = camera.Eye();
  const gp_Dir direction = camera.Direction();
  double nearest = std::numeric_limits<double>::max();
  for (int corner = 0; corner < 8; ++corner) {
    const gp_Pnt at((corner & 1) != 0 ? box.CornerMax().x() : box.CornerMin().x(),
                    (corner & 2) != 0 ? box.CornerMax().y() : box.CornerMin().y(),
                    (corner & 4) != 0 ? box.CornerMax().z() : box.CornerMin().z());
    nearest = std::min(nearest, gp_Vec(eye, at).Dot(gp_Vec(direction)));
  }
  return std::clamp(nearest, camera.ZNear(), camera.ZFar());
}

const Graphic3d_PolygonOffset& BodyStencilStructure::facesOffset() const {
  if (m_role == Role::Free) {
    m_facesOffset = facesOffsetOf(*this);
  }
  return m_facesOffset;
}

void BodyStencilStructure::Render(const occ::handle<OpenGl_Workspace>& workspace) const {
  drawFacesBefore(*this, workspace);
  renderInFrame(*this, m_frame.get(), workspace);
}

occ::handle<Graphic3d_CStructure> BodyStencilStructure::ShadowLink(
    const occ::handle<Graphic3d_StructureManager>& manager) const {
  // As OpenGl_Structure makes its shadows (OpenGl_StructureShadow).
  return new BodyStencilShadow(manager, occ::handle<BodyStencilStructure>(this));
}

BodyStencilPart::Role BodyStencilShadow::role() const {
  // The shadow of a body's edges where they are drawn (a selection's, in
  // the visible edges' layer, drawn after them): as those edges. The
  // shadow of its faces that is a selection's fill: as a fill (mitcad#7104;
  // OCCT draws it with their aspect's fill offset).
  if (m_fill) {
    return m_body->role() == Role::Faces ? Role::Fill : Role::None;
  }
  if (m_body->role() == Role::Edges && ZLayer() == m_body->ZLayer()) {
    return Role::Edges;
  }
  // In the top layer a hover (mitcad#7106): the Browser's or the view's of a
  // whole body, or the view's of the part or the plane under the pointer; in
  // the sketch points' layer that of a point (mitcad#7897). A shadow in
  // another layer (through the bodies, without a depth test) is drawn as OCCT
  // draws it.
  const BodyStencilFrame* frame = BodyStencilView::drawnFrame();
  if (IsForHighlight &&
      (ZLayer() == Graphic3d_ZLayerId_Top || (frame != nullptr && ZLayer() == frame->pointLayer()))) {
    if (ofBody() || (frame != nullptr && frame->hovered())) {
      return Role::Hover;
    }
  }
  return Role::None;
}

std::uint8_t BodyStencilShadow::id() const {
  if (ofBody()) {
    return m_body->id();
  }
  const BodyStencilFrame* frame = BodyStencilView::drawnFrame();
  return frame != nullptr ? frame->hovered().value_or(0) : std::uint8_t{0};
}

const Graphic3d_PolygonOffset& BodyStencilShadow::facesOffset() const {
  if (ofBody()) {
    return m_body->facesOffset();
  }
  m_ownOffset = facesOffsetOf(*m_body);
  return m_ownOffset;
}

void BodyStencilShadow::Render(const occ::handle<OpenGl_Workspace>& workspace) const {
  drawFacesBefore(*this, workspace);
  BodyStencilFrame* frame = m_body->frame();
  renderInFrame(*this, frame != nullptr ? frame : BodyStencilView::drawnFrame(), workspace);
}

occ::handle<Graphic3d_CStructure> BodyStencilDriver::CreateStructure(
    const occ::handle<Graphic3d_StructureManager>& manager) {
  // As OpenGl_GraphicDriver makes its own.
  occ::handle<BodyStencilStructure> structure = new BodyStencilStructure(manager);
  myMapOfStructure.Bind(structure->Identification(), structure.get());
  return structure;
}

occ::handle<Graphic3d_CView> BodyStencilDriver::CreateView(const occ::handle<Graphic3d_StructureManager>& manager) {
  // As OpenGl_GraphicDriver makes its own, with the driver's layers.
  occ::handle<OpenGl_View> view = new BodyStencilView(manager, this, myCaps, &myStateCounter);
  myMapOfView.Add(view);
  for (NCollection_List<occ::handle<Graphic3d_Layer>>::Iterator layer(myLayers); layer.More(); layer.Next()) {
    view->InsertLayerAfter(layer.Value()->LayerId(), layer.Value()->LayerSettings(), Graphic3d_ZLayerId_UNKNOWN);
  }
  return view;
}

namespace {
// The full redraw under way, the redraw under way (full or of the
// immediate layers alone), the view it draws, and the number the next one
// takes.
unsigned int g_fullRedraw = 0;
unsigned int g_pass = 0;
const BodyStencilView* g_view = nullptr;
unsigned int g_nextRedraw = 1;

unsigned int nextRedraw() {
  const unsigned int number = g_nextRedraw++;
  if (g_nextRedraw == 0) {
    g_nextRedraw = 1; // 0 is "none"
  }
  return number;
}
} // namespace

void BodyStencilView::Redraw() {
  const unsigned int outerFull = g_fullRedraw;
  const unsigned int outerPass = g_pass;
  const BodyStencilView* outerView = g_view;
  g_fullRedraw = nextRedraw();
  g_pass = g_fullRedraw;
  g_view = this;
  m_lastFullRedraw = g_fullRedraw;
  const auto restore = [outerFull, outerPass, outerView] {
    g_fullRedraw = outerFull;
    g_pass = outerPass;
    g_view = outerView;
  };
  try {
    OpenGl_View::Redraw();
  } catch (...) {
    restore();
    throw;
  }
  restore();
}

void BodyStencilView::RedrawImmediate() {
  // Not a full redraw: the bodies' frame stays closed; the highlights'
  // pass is this redraw's own (mitcad#5399).
  const unsigned int outerFull = g_fullRedraw;
  const unsigned int outerPass = g_pass;
  const BodyStencilView* outerView = g_view;
  g_fullRedraw = 0;
  g_pass = nextRedraw();
  g_view = this;
  const auto restore = [outerFull, outerPass, outerView] {
    g_fullRedraw = outerFull;
    g_pass = outerPass;
    g_view = outerView;
  };
  try {
    OpenGl_View::RedrawImmediate();
  } catch (...) {
    restore();
    throw;
  }
  restore();
}

void BodyStencilView::ZFitAllBounds(Bnd_Box& primary, Bnd_Box& graphic) const {
  OpenGl_View::ZFitAllBounds(primary, graphic);
  // OCCT's Window() dereferences the GL window even in offscreen views.
  if (GlWindow().IsNull()) {
    return;
  }
  const occ::handle<Aspect_Window> window = Window();
  const occ::handle<Graphic3d_Camera>& camera = Camera();
  if (m_groups.size() < 2 || window.IsNull() || camera.IsNull()) {
    return;
  }
  int width = 0;
  int height = 0;
  window->Size(width, height);
  if (const std::optional<std::size_t> group = depthGroup(*camera, m_groups, height)) {
    primary = m_groups[*group];
    graphic = depthBounds(*camera, graphic, primary);
  }
}

unsigned int BodyStencilView::fullRedraw() { return g_fullRedraw; }

unsigned int BodyStencilView::pass() { return g_pass; }

BodyStencilFrame* BodyStencilView::drawnFrame() { return g_view != nullptr ? g_view->m_bodyFrame.get() : nullptr; }

BodyStencilFinisher::BodyStencilFinisher(std::shared_ptr<BodyStencilFrame> frame, bool highlights)
    : m_frame(std::move(frame)), m_highlights(highlights) {
  // Never culled (OCCT draws an infinite structure always). It has no
  // bounds: OCCT's fit takes the middle of an infinite structure's box.
  SetInfiniteState(true);
}

void BodyStencilFinisher::Compute(const occ::handle<PrsMgr_PresentationManager>&,
                                  const occ::handle<Prs3d_Presentation>& presentation, const int) {
  // Never culled: OCCT draws an infinite structure always. The object's
  // infinite state reaches only the presentations it already has when it is
  // set (PrsMgr_PresentableObject::SetInfiniteState; Fill passes it on to no
  // new one), so the presentation is made infinite here (mitcad#5450). As a
  // finite structure without bounds it was culled in the views whose
  // frustum left out the place OCCT's culling put it, and the frame's
  // second pass was not drawn there: zoomed in on a stiffener standing on a
  // plate, its foot edge kept only its half over the stiffener.
  presentation->SetInfiniteState(true);
  const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
  // No bounds (see the constructor): an infinite structure's group is not
  // empty without them.
  const occ::handle<OpenGl_Group> glGroup = occ::handle<OpenGl_Group>::DownCast(group);
  if (!glGroup.IsNull()) {
    glGroup->AddElement(new FinishElement(m_frame, m_highlights));
  }
}

} // namespace mitcad
