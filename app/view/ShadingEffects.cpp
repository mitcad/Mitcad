// SPDX-License-Identifier: MIT
#include "ShadingEffects.hpp"

#include "BodyStencil.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstring>
#include <utility>

#include <Graphic3d_Camera.hxx>
#include <Graphic3d_DisplayPriority.hxx>
#include <Graphic3d_Group.hxx>
#include <Graphic3d_Layer.hxx>
#include <Graphic3d_TransformUtils.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Mat4.hxx>
#include <OpenGl_ArbFBO.hxx>
#include <OpenGl_Context.hxx>
#include <OpenGl_Element.hxx>
#include <OpenGl_GlCore11Fwd.hxx>
#include <OpenGl_GlCore15.hxx>
#include <OpenGl_GlCore20.hxx>
#include <OpenGl_Group.hxx>
#include <OpenGl_RenderFilter.hxx>
#include <OpenGl_ShaderManager.hxx>
#include <OpenGl_View.hxx>
#include <QDebug>
#include <TopLoc_Datum3D.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_XYZ.hxx>

namespace mitcad {
namespace {

// OpenGL's names that not every platform's headers have.
constexpr GLenum kReadFramebuffer = 0x8CA8;
constexpr GLenum kDrawFramebuffer = 0x8CA9;
constexpr GLenum kReadFramebufferBinding = 0x8CAA;
constexpr GLenum kDrawFramebufferBinding = 0x8CA6;
constexpr GLenum kFramebuffer = 0x8D40;
constexpr GLenum kRenderbuffer = 0x8D41;
constexpr GLenum kRenderbufferBinding = 0x8CA7;
constexpr GLenum kFramebufferComplete = 0x8CD5;
constexpr GLenum kDepthAttachment = 0x8D00;
constexpr GLenum kColorAttachment0 = 0x8CE0;
constexpr GLenum kDepthComponent = 0x1902;
constexpr GLenum kDepthComponent24 = 0x81A6;
constexpr GLenum kR8 = 0x8229;
constexpr GLenum kR16 = 0x822A;
constexpr GLenum kRed = 0x1903;
constexpr GLenum kUnsignedByte = 0x1401;
constexpr GLenum kUnsignedShort = 0x1403;
constexpr GLenum kFloat = 0x1406;
constexpr GLenum kTextureBinding2d = 0x8069;
constexpr GLenum kClampToEdge = 0x812F;
constexpr GLenum kActiveTexture = 0x84E0;
constexpr GLenum kTexture0 = 0x84C0;
constexpr GLenum kMultisample = 0x809D;
constexpr GLenum kSampleAlphaToCoverage = 0x809E;
constexpr GLenum kDepthClamp = 0x864F;
constexpr GLenum kPolygonMode = 0x0B40;
constexpr GLenum kCurrentProgram = 0x8B8D;
constexpr GLenum kLinkStatus = 0x8B82;
constexpr GLenum kVertexShader = 0x8B31;
constexpr GLenum kFragmentShader = 0x8B30;
constexpr GLenum kColorWriteMask = 0x0C23;
constexpr GLenum kStencilWriteMask = 0x0B98;
constexpr GLenum kBlendDstRgb = 0x80C8;
constexpr GLenum kBlendSrcRgb = 0x80C9;
constexpr GLenum kBlendDstAlpha = 0x80CA;
constexpr GLenum kBlendSrcAlpha = 0x80CB;

// The side of the picture from below, in pixels: the shadow is soft, so that
// no more is seen of a finer one.
constexpr int kShadowPixels = 256;
// The two blurs' widths (standard deviations) as parts of the model's size,
// and how much of the shadow each gives.
constexpr double kWideBlur = 0.09;
constexpr double kNarrowBlur = 0.02;
constexpr float kWideShare = 0.45f;
constexpr float kNarrowShare = 0.55f;
// A blur of three boxes ends this many widths away: the square reaches so far
// beyond the bodies, and the shadow is nothing at its rim.
constexpr double kBlurReach = 3.3;
// The darkest the ground gets, in linear light.
constexpr float kShadowStrength = 0.7f;
// How far away a face still takes light, as a part of the diagonal of the box
// round the bodies.
constexpr double kOcclusionReach = 0.08;

// A square on the ground; `place` puts it into the picture. The picture from
// below has the ground's x mirrored.
constexpr const char* kGroundVertexShader = R"(#version 330
uniform mat4 place;
uniform float side;
out vec2 at;
void main() {
  vec2 corner = vec2(gl_VertexID & 1, gl_VertexID >> 1);
  at = vec2(1.0 - corner.x, corner.y);
  gl_Position = place * vec4((corner - 0.5) * side, 0.0, 1.0);
}
)";
constexpr const char* kGroundFragmentShader = R"(#version 330
uniform sampler2D shadow;
uniform float strength;
in vec2 at;
out vec4 color;
void main() { color = vec4(0.0, 0.0, 0.0, strength * texture(shadow, at).r); }
)";

// A triangle over the whole view.
constexpr const char* kViewVertexShader = R"(#version 330
void main() {
  gl_Position = vec4(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0, 0.0, 1.0);
}
)";

// How much light reaches each pixel's face: 24 places on a spiral round it,
// turned differently in each of 4 x 4 pixels. A place counts by how squarely
// it stands over the face and by how near it is. The face's normal comes from
// the depth beside the pixel, on the side that is the same face. What the
// depth buffer's steps and a round face's facets make of a flat one is left
// out.
constexpr const char* kOcclusionFragmentShader = R"(#version 330
uniform sampler2D depths;
uniform mat4 projection;
uniform vec4 viewport;
uniform float zeroToOne;
uniform float radius;
out vec4 color;

float depthAt(ivec2 pixel) {
  return texelFetch(depths, clamp(pixel, ivec2(viewport.xy), ivec2(viewport.xy + viewport.zw) - 1), 0).r;
}
float along(float depth) {
  float z = zeroToOne > 0.5 ? depth : 2.0 * depth - 1.0;
  return projection[2][3] != 0.0 ? -projection[3][2] / (z + projection[2][2])
                                 : (z - projection[3][2]) / projection[2][2];
}
vec3 place(ivec2 pixel, float depth) {
  vec2 seen = 2.0 * (vec2(pixel) + 0.5 - viewport.xy) / viewport.zw - 1.0;
  float z = along(depth);
  float w = projection[2][3] * z + projection[3][3];
  return vec3((seen.x * w - projection[2][0] * z - projection[3][0]) / projection[0][0],
              (seen.y * w - projection[2][1] * z - projection[3][1]) / projection[1][1], z);
}
vec3 beside(ivec2 pixel, vec3 here, ivec2 way) {
  vec3 after = place(pixel + way, depthAt(pixel + way)) - here;
  vec3 before = here - place(pixel - way, depthAt(pixel - way));
  return abs(after.z) < abs(before.z) ? after : before;
}

void main() {
  color = vec4(1.0);
  ivec2 pixel = ivec2(gl_FragCoord.xy);
  float depth = depthAt(pixel);
  if (depth >= 1.0) {
    return;
  }
  vec3 here = place(pixel, depth);
  float size = length(place(pixel + ivec2(1, 0), depth) - here);
  float reach = min(radius / size, 0.12 * viewport.w);
  if (reach < 1.5) {
    return;
  }
  vec3 normal = normalize(cross(beside(pixel, here, ivec2(1, 0)), beside(pixel, here, ivec2(0, 1))));
  float farthest = reach * size;
  float grain = 4.0 * abs(along(depth) - along(depth - 1.2e-7));
  float turn = float((pixel.x & 3) * 4 + (pixel.y & 3)) * 0.39269908;
  float taken = 0.0;
  for (int i = 0; i < 24; ++i) {
    float angle = turn + float(i) * 2.3999632;
    ivec2 other = pixel + ivec2(round(reach * (float(i) + 0.5) / 24.0 * vec2(cos(angle), sin(angle))));
    if (other == pixel || any(lessThan(vec2(other), viewport.xy)) ||
        any(greaterThanEqual(vec2(other), viewport.xy + viewport.zw))) {
      continue;
    }
    float there = depthAt(other);
    if (there >= 1.0) {
      continue;
    }
    vec3 to = place(other, there) - here;
    float apart = length(to);
    float above = dot(to, normal) - grain - 0.08 * apart;
    if (above > 0.0) {
      taken += above / apart * max(0.0, 1.0 - apart * apart / (farthest * farthest));
    }
  }
  color = vec4(vec3(1.0 - 0.8 * min(1.0, 2.5 * taken / 24.0)), 1.0);
}
)";

// The mean of the 4 x 4 pixels round each one that lie at about its depth:
// one of each turn of the spiral.
constexpr const char* kSmoothFragmentShader = R"(#version 330
uniform sampler2D shade;
uniform sampler2D depths;
uniform mat4 projection;
uniform vec4 viewport;
uniform float zeroToOne;
uniform float radius;
out vec4 color;

float along(ivec2 pixel) {
  float depth = texelFetch(depths, pixel, 0).r;
  float z = zeroToOne > 0.5 ? depth : 2.0 * depth - 1.0;
  return projection[2][3] != 0.0 ? -projection[3][2] / (z + projection[2][2])
                                 : (z - projection[3][2]) / projection[2][2];
}

void main() {
  ivec2 pixel = ivec2(gl_FragCoord.xy);
  ivec2 first = ivec2(viewport.xy);
  ivec2 last = ivec2(viewport.xy + viewport.zw) - 1;
  float here = along(pixel);
  float size = 2.0 * (projection[2][3] * here + projection[3][3]) / (projection[1][1] * viewport.w);
  float same = 0.25 * radius + 8.0 * size;
  float sum = 0.0;
  float count = 0.0;
  for (int y = -2; y < 2; ++y) {
    for (int x = -2; x < 2; ++x) {
      ivec2 other = clamp(pixel + ivec2(x, y), first, last);
      if (abs(along(other) - here) <= same) {
        sum += texelFetch(shade, other, 0).r;
        count += 1.0;
      }
    }
  }
  color = vec4(vec3(count > 0.0 ? sum / count : 1.0), 1.0);
}
)";

// OpenGL's own state, changed under OCCT's record of it and put back.
class KeptState {
public:
  explicit KeptState(const occ::handle<OpenGl_Context>& gl) : m_gl(gl) {
    OpenGl_GlCore11Fwd* f = gl->core11fwd;
    // Errors left from before are not this drawing's.
    for (int i = 0; i < 8 && f->glGetError() != GL_NO_ERROR; ++i) {
    }
    for (std::size_t i = 0; i < kSwitches.size(); ++i) {
      m_on[i] = f->glIsEnabled(kSwitches[i]) == GL_TRUE;
    }
    f->glGetBooleanv(GL_DEPTH_WRITEMASK, &m_depthMask);
    f->glGetBooleanv(kColorWriteMask, m_colorMask.data());
    f->glGetIntegerv(GL_DEPTH_FUNC, &m_depthFunc);
    f->glGetIntegerv(kStencilWriteMask, &m_stencilMask);
    f->glGetIntegerv(kPolygonMode, m_polygonMode.data());
    f->glGetIntegerv(kCurrentProgram, &m_program);
    f->glGetIntegerv(kBlendSrcRgb, &m_blend[0]);
    f->glGetIntegerv(kBlendDstRgb, &m_blend[1]);
    f->glGetIntegerv(kBlendSrcAlpha, &m_blend[2]);
    f->glGetIntegerv(kBlendDstAlpha, &m_blend[3]);
    f->glGetIntegerv(kReadFramebufferBinding, &m_read);
    f->glGetIntegerv(kDrawFramebufferBinding, &m_draw);
    f->glGetIntegerv(kActiveTexture, &m_active);
    // The units of the test at the lines' centre: no texture of a body's and
    // no sampler is on them.
    for (int i = 0; i < 2; ++i) {
      m_units[i] = static_cast<GLint>(gl->ShaderManager()->LineFacesDepthTexUnit(i == 1));
      gl->core15fwd->glActiveTexture(kTexture0 + static_cast<GLenum>(m_units[i]));
      f->glGetIntegerv(kTextureBinding2d, &m_bound[i]);
    }
  }
  KeptState(const KeptState&) = delete;
  KeptState& operator=(const KeptState&) = delete;
  ~KeptState() {
    OpenGl_GlCore11Fwd* f = m_gl->core11fwd;
    for (int i = 0; i < 2; ++i) {
      m_gl->core15fwd->glActiveTexture(kTexture0 + static_cast<GLenum>(m_units[i]));
      f->glBindTexture(GL_TEXTURE_2D, static_cast<GLuint>(m_bound[i]));
    }
    m_gl->core15fwd->glActiveTexture(static_cast<GLenum>(m_active));
    m_gl->arbFBO->glBindFramebuffer(kReadFramebuffer, static_cast<GLuint>(m_read));
    m_gl->arbFBO->glBindFramebuffer(kDrawFramebuffer, static_cast<GLuint>(m_draw));
    m_gl->core15fwd->glBlendFuncSeparate(static_cast<GLenum>(m_blend[0]), static_cast<GLenum>(m_blend[1]),
                                         static_cast<GLenum>(m_blend[2]), static_cast<GLenum>(m_blend[3]));
    m_gl->core20fwd->glUseProgram(static_cast<GLuint>(m_program));
    f->glPolygonMode(GL_FRONT_AND_BACK, static_cast<GLenum>(m_polygonMode[0]));
    f->glStencilMask(static_cast<GLuint>(m_stencilMask));
    f->glDepthFunc(static_cast<GLenum>(m_depthFunc));
    f->glColorMask(m_colorMask[0], m_colorMask[1], m_colorMask[2], m_colorMask[3]);
    f->glDepthMask(m_depthMask);
    for (std::size_t i = 0; i < kSwitches.size(); ++i) {
      set(kSwitches[i], m_on[i]);
    }
  }

  void set(GLenum name, bool on) const { on ? m_gl->core11fwd->glEnable(name) : m_gl->core11fwd->glDisable(name); }
  // For a drawing of its own over the framebuffer's colours: no test, no
  // depth; the framebuffer's alpha stays (Qt composes with it).
  void plain() const {
    OpenGl_GlCore11Fwd* f = m_gl->core11fwd;
    for (const GLenum name : kSwitches) {
      set(name, name == kMultisample);
    }
    f->glDepthMask(GL_FALSE);
    f->glColorMask(GL_TRUE, GL_TRUE, GL_TRUE, GL_FALSE);
    f->glPolygonMode(GL_FRONT_AND_BACK, GL_FILL);
  }
  // `texture` on the first or the second unit, whose number is the sampler's.
  GLint bind(int unit, unsigned int texture) const {
    m_gl->core15fwd->glActiveTexture(kTexture0 + static_cast<GLenum>(m_units[unit]));
    m_gl->core11fwd->glBindTexture(GL_TEXTURE_2D, texture);
    return m_units[unit];
  }
  GLuint drawnFramebuffer() const { return static_cast<GLuint>(m_draw); }

private:
  static constexpr std::array<GLenum, 10> kSwitches = {
      GL_DEPTH_TEST, GL_STENCIL_TEST,        GL_CULL_FACE, GL_SCISSOR_TEST, GL_POLYGON_OFFSET_FILL,
      GL_BLEND,      kSampleAlphaToCoverage, kDepthClamp,  kMultisample,    GL_DITHER};
  occ::handle<OpenGl_Context> m_gl;
  std::array<bool, 10> m_on{};
  GLboolean m_depthMask = GL_TRUE;
  std::array<GLboolean, 4> m_colorMask{};
  GLint m_depthFunc = GL_LEQUAL;
  GLint m_stencilMask = 0xFF;
  std::array<GLint, 2> m_polygonMode = {GL_FILL, GL_FILL};
  GLint m_program = 0;
  std::array<GLint, 4> m_blend{};
  GLint m_read = 0;
  GLint m_draw = 0;
  GLint m_active = 0;
  std::array<GLint, 2> m_units{};
  std::array<GLint, 2> m_bound{};
};

// What both need of the driver.
bool canDraw(const occ::handle<OpenGl_Context>& gl) {
  return gl->GraphicsLibrary() == Aspect_GraphicsLibrary_OpenGL && gl->IsGlGreaterEqual(3, 3) &&
         gl->arbFBO != nullptr && gl->core15fwd != nullptr && gl->core20fwd != nullptr;
}

// A texture of one channel, made empty or with `pixels`.
void fillTexture(OpenGl_GlCore11Fwd* f, GLenum internal, int width, int height, GLenum type, const void* pixels,
                 GLint filter) {
  f->glTexImage2D(GL_TEXTURE_2D, 0, static_cast<GLint>(internal), width, height, 0, kRed, type, pixels);
  f->glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, filter);
  f->glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, filter);
  f->glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, static_cast<GLint>(kClampToEdge));
  f->glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, static_cast<GLint>(kClampToEdge));
}

// A square picture blurred: three running means along its rows and three
// along its columns, near a Gaussian of `width` pixels; nothing lies outside.
void blur(std::vector<float>& picture, int side, double width) {
  const int radius = std::max(1, static_cast<int>(std::lround((std::sqrt(4.0 * width * width + 1.0) - 1.0) / 2.0)));
  const float share = 1.0f / static_cast<float>(2 * radius + 1);
  std::vector<float> line(static_cast<std::size_t>(side));
  for (const bool rows : {true, false}) {
    const std::size_t step = rows ? 1 : static_cast<std::size_t>(side);
    const std::size_t next = rows ? static_cast<std::size_t>(side) : 1;
    for (int i = 0; i < side; ++i) {
      float* at = picture.data() + static_cast<std::size_t>(i) * next;
      for (int pass = 0; pass < 3; ++pass) {
        for (int k = 0; k < side; ++k) {
          line[static_cast<std::size_t>(k)] = at[static_cast<std::size_t>(k) * step];
        }
        double sum = 0.0;
        for (int k = 0; k < std::min(radius, side); ++k) {
          sum += line[static_cast<std::size_t>(k)];
        }
        for (int k = 0; k < side; ++k) {
          if (k + radius < side) {
            sum += line[static_cast<std::size_t>(k + radius)];
          }
          if (k - radius - 1 >= 0) {
            sum -= line[static_cast<std::size_t>(k - radius - 1)];
          }
          at[static_cast<std::size_t>(k) * step] = std::max(0.0f, static_cast<float>(sum) * share);
        }
      }
    }
  }
}

void mix(std::uint64_t& signature, double value) {
  std::uint64_t bits = 0;
  static_assert(sizeof(bits) == sizeof(value));
  std::memcpy(&bits, &value, sizeof(bits));
  signature = (signature ^ bits) * 1099511628211ULL;
  signature ^= signature >> 32;
}

class GroundShadowElement final : public OpenGl_Element {
public:
  explicit GroundShadowElement(std::shared_ptr<BodyStencilFrame> frame) : m_frame(std::move(frame)) {}
  void Render(const occ::handle<OpenGl_Workspace>& workspace) const override {
    m_frame->effects().drawGroundShadow(workspace);
  }
  void Release(OpenGl_Context* context) override { m_frame->effects().release(context); }
  // Drawn once a frame, not in OCCT's pass of the see-through parts.
  bool IsFillDrawMode() const override { return false; }

private:
  std::shared_ptr<BodyStencilFrame> m_frame;
};

} // namespace

bool ShadingEffects::setWanted(const Wanted& wanted) {
  if (wanted == m_wanted) {
    return false;
  }
  m_wanted = wanted;
  if (!wanted.groundShadows) {
    m_notedShadow.clear(); // logged again when next drawn
  }
  if (!wanted.ambientOcclusion) {
    m_notedOcclusion.clear();
  }
  return true;
}

void ShadingEffects::noteShadow(const QString& state) {
  if (state != m_notedShadow) {
    m_notedShadow = state;
    qDebug().noquote() << QStringLiteral("View ground shadow: %1").arg(state);
  }
}

void ShadingEffects::noteOcclusion(const QString& state) {
  if (m_wanted.ambientOcclusion && state != m_notedOcclusion) {
    m_notedOcclusion = state;
    qDebug().noquote() << QStringLiteral("View ambient occlusion: %1").arg(state);
  }
}

bool ShadingEffects::ready(const occ::handle<OpenGl_Context>& gl, Program& program, const char* vertex,
                           const char* fragment) {
  if (program.id != 0 || program.failed) {
    return program.id != 0;
  }
  OpenGl_GlCore20* g = gl->core20fwd;
  const GLuint made = g->glCreateProgram();
  for (const GLenum stage : {kVertexShader, kFragmentShader}) {
    const char* source = stage == kVertexShader ? vertex : fragment;
    const GLuint shader = g->glCreateShader(stage);
    g->glShaderSource(shader, 1, &source, nullptr);
    g->glCompileShader(shader);
    g->glAttachShader(made, shader);
    g->glDeleteShader(shader); // with the program
  }
  g->glLinkProgram(made);
  GLint linked = GL_FALSE;
  g->glGetProgramiv(made, kLinkStatus, &linked);
  if (linked == GL_FALSE) {
    g->glDeleteProgram(made);
    program.failed = true;
    return false;
  }
  program.id = made;
  return true;
}

ShadingEffects::Casters ShadingEffects::castersOf(const OpenGl_View& view) {
  Casters casters;
  casters.signature = 14695981039346656037ULL;
  const int viewId = view.Identification();
  for (NCollection_List<occ::handle<Graphic3d_Layer>>::Iterator layer(view.Layers()); layer.More(); layer.Next()) {
    for (int priority = Graphic3d_DisplayPriority_Bottom; priority <= Graphic3d_DisplayPriority_Topmost; ++priority) {
      const NCollection_IndexedMap<const Graphic3d_CStructure*>& drawn =
          layer.Value()->Structures(static_cast<Graphic3d_DisplayPriority>(priority));
      for (int i = 1; i <= drawn.Extent(); ++i) {
        // Not whether OCCT culled it: a body beside the picture casts its
        // shadow into it.
        const auto* body = dynamic_cast<const BodyStencilStructure*>(drawn.FindKey(i));
        if (body == nullptr || !body->castsShadow() || !body->IsVisible(viewId)) {
          continue;
        }
        const Graphic3d_BndBox3d& box = body->BoundingBox();
        if (!box.IsValid() || !body->TransformPersistence().IsNull()) {
          continue;
        }
        casters.structures.push_back(body);
        const gp_Pnt low(box.CornerMin().x(), box.CornerMin().y(), box.CornerMin().z());
        const gp_Pnt high(box.CornerMax().x(), box.CornerMax().y(), box.CornerMax().z());
        casters.box.Add(low);
        casters.box.Add(high);
        mix(casters.signature, body->Identification());
        for (int axis = 1; axis <= 3; ++axis) {
          mix(casters.signature, low.Coord(axis));
          mix(casters.signature, high.Coord(axis));
        }
        if (!body->Transformation().IsNull()) {
          const gp_Trsf& placed = body->Transformation()->Trsf();
          for (int row = 1; row <= 3; ++row) {
            for (int column = 1; column <= 4; ++column) {
              mix(casters.signature, placed.Value(row, column));
            }
          }
        }
      }
    }
  }
  return casters;
}

bool ShadingEffects::makeGroundShadow(const occ::handle<OpenGl_Workspace>& workspace, const Casters& casters,
                                      QString& why) {
  const occ::handle<OpenGl_Context>& gl = workspace->GetGlContext();
  if (!canDraw(gl) || !ready(gl, m_shadowProgram, kGroundVertexShader, kGroundFragmentShader)) {
    why = QStringLiteral("none, it needs OpenGL 3.3");
    return false;
  }
  double x0 = 0.0;
  double y0 = 0.0;
  double z0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;
  double z1 = 0.0;
  casters.box.Get(x0, y0, z0, x1, y1, z1);
  const double across = std::max({x1 - x0, y1 - y0, 1.0e-3});
  const double size = across + 0.5 * std::min(z1 - z0, 3.0 * across);
  m_centreX = 0.5 * (x0 + x1);
  m_centreY = 0.5 * (y0 + y1);
  m_side = across + 2.0 * kBlurReach * kWideBlur * size;
  // Straight up from just under the bodies: x to the left, y up. The depth is
  // the height, from 0 at `bottom` to 1 at `bottom` + `height`.
  const double spare = 0.01 * size;
  const double bottom = z0 - spare;
  const double height = z1 - z0 + 2.0 * spare;

  OpenGl_GlCore11Fwd* f = gl->core11fwd;
  std::vector<float> depths(static_cast<std::size_t>(kShadowPixels) * kShadowPixels, 1.0f);
  bool drawn = false;
  // OCCT's record and OpenGL's state alike before and after: the state below
  // is put back under a record that the bodies' own aspects and programs
  // change.
  const auto plainRecord = [&workspace] {
    // Resets the applied aspect and takes the program away, as each redraw of
    // OCCT does first. ResetAppliedAspect() itself is not exported from
    // OCCT's library on Windows.
    workspace->Activate();
  };
  plainRecord();
  {
    const KeptState kept(gl);
    OpenGl_ArbFBO* fbo = gl->arbFBO;
    if (m_fromBelow == 0) {
      fbo->glGenFramebuffers(1, &m_fromBelow);
      fbo->glGenRenderbuffers(1, &m_fromBelowDepth);
      GLint renderbuffer = 0;
      f->glGetIntegerv(kRenderbufferBinding, &renderbuffer);
      fbo->glBindRenderbuffer(kRenderbuffer, m_fromBelowDepth);
      fbo->glRenderbufferStorage(kRenderbuffer, kDepthComponent24, kShadowPixels, kShadowPixels);
      fbo->glBindRenderbuffer(kRenderbuffer, static_cast<GLuint>(renderbuffer));
      fbo->glBindFramebuffer(kFramebuffer, m_fromBelow);
      fbo->glFramebufferRenderbuffer(kFramebuffer, kDepthAttachment, kRenderbuffer, m_fromBelowDepth);
      f->glDrawBuffer(GL_NONE);
      f->glReadBuffer(GL_NONE);
    }
    fbo->glBindFramebuffer(kFramebuffer, m_fromBelow);
    if (fbo->glCheckFramebufferStatus(kFramebuffer) == kFramebufferComplete) {
      const int* viewport = gl->Viewport();
      const int before[4] = {viewport[0], viewport[1], viewport[2], viewport[3]};
      const int square[4] = {0, 0, kShadowPixels, kShadowPixels};
      gl->ResizeViewport(square);
      const bool colors = gl->SetColorMask(false);
      for (const GLenum name : {static_cast<GLenum>(GL_STENCIL_TEST), static_cast<GLenum>(GL_SCISSOR_TEST),
                                static_cast<GLenum>(GL_BLEND), kDepthClamp}) {
        kept.set(name, false);
      }
      kept.set(GL_DEPTH_TEST, true);
      f->glDepthFunc(GL_LEQUAL);
      f->glDepthMask(GL_TRUE);
      f->glClearDepth(1.0);
      f->glClear(GL_DEPTH_BUFFER_BIT);
      const bool zeroToOne = workspace->View()->Camera()->IsZeroToOneDepth();
      NCollection_Mat4<float> projection;
      projection.SetValue(0, 0, static_cast<float>(2.0 / m_side));
      projection.SetValue(1, 1, static_cast<float>(2.0 / m_side));
      projection.SetValue(2, 2, static_cast<float>((zeroToOne ? -1.0 : -2.0) / height));
      projection.SetValue(2, 3, zeroToOne ? 0.0f : -1.0f);
      // Opaque and see-through faces alike.
      const int filter = workspace->RenderFilter();
      workspace->SetRenderFilter(OpenGl_RenderFilter_SkipTrsfPersistence);
      gl->ProjectionState.Push();
      gl->ProjectionState.SetCurrent(projection);
      gl->ApplyProjectionMatrix();
      gl->WorldViewState.Push();
      for (const BodyStencilStructure* body : casters.structures) {
        // OCCT draws a structure about its layer's origin.
        gp_XYZ origin(0.0, 0.0, 0.0);
        if (const occ::handle<Graphic3d_Layer> layer = workspace->View()->Layer(body->ZLayer()); !layer.IsNull()) {
          origin = layer->LayerSettings().Origin();
        }
        NCollection_Mat4<float> up;
        up.SetValue(0, 0, -1.0f);
        up.SetValue(2, 2, -1.0f);
        up.SetValue(0, 3, static_cast<float>(m_centreX - origin.X()));
        up.SetValue(1, 3, static_cast<float>(origin.Y() - m_centreY));
        up.SetValue(2, 3, static_cast<float>(bottom - origin.Z()));
        gl->WorldViewState.SetCurrent(up);
        gl->ApplyWorldViewMatrix();
        body->renderPlain(workspace);
      }
      gl->WorldViewState.Pop();
      gl->ApplyWorldViewMatrix();
      gl->ProjectionState.Pop();
      gl->ApplyProjectionMatrix();
      gl->ApplyModelViewMatrix();
      workspace->SetRenderFilter(filter);
      plainRecord();
      f->glReadPixels(0, 0, kShadowPixels, kShadowPixels, kDepthComponent, kFloat, depths.data());
      drawn = f->glGetError() == GL_NO_ERROR;
      gl->SetColorMask(colors);
      gl->ResizeViewport(before);
    }
  }
  if (!drawn) {
    why = QStringLiteral("none, the driver could not draw the bodies from below");
    return false;
  }
  const float lowest = *std::min_element(depths.begin(), depths.end());
  if (lowest >= 1.0f) {
    why = QStringLiteral("none, no body shown");
    return false;
  }
  m_ground = bottom + static_cast<double>(lowest) * height;

  // Where a body covers the sky, the less the higher it stands.
  std::vector<float> narrow(depths.size(), 0.0f);
  std::vector<float> wide(depths.size(), 0.0f);
  for (std::size_t i = 0; i < depths.size(); ++i) {
    if (depths[i] < 1.0f) {
      const double above = static_cast<double>(depths[i] - lowest) * height / size;
      narrow[i] = static_cast<float>(std::exp(-above / 0.08));
      wide[i] = static_cast<float>(std::exp(-above / 0.6));
    }
  }
  const double pixels = kShadowPixels * size / m_side; // the model's size in pixels
  blur(narrow, kShadowPixels, kNarrowBlur * pixels);
  blur(wide, kShadowPixels, kWideBlur * pixels);
  std::vector<std::uint16_t> shadow(depths.size());
  for (std::size_t i = 0; i < shadow.size(); ++i) {
    const float dark = std::clamp(kNarrowShare * narrow[i] + kWideShare * wide[i], 0.0f, 1.0f);
    shadow[i] = static_cast<std::uint16_t>(dark * 65535.0f + 0.5f);
  }
  const KeptState kept(gl);
  if (m_shadow == 0) {
    f->glGenTextures(1, &m_shadow);
  }
  kept.bind(0, m_shadow);
  fillTexture(f, kR16, kShadowPixels, kShadowPixels, kUnsignedShort, shadow.data(), GL_LINEAR);
  if (f->glGetError() != GL_NO_ERROR) {
    why = QStringLiteral("none, the driver could not make its texture");
    return false;
  }
  return true;
}

void ShadingEffects::drawGroundShadow(const occ::handle<OpenGl_Workspace>& workspace) {
  const occ::handle<OpenGl_Context>& gl = workspace->GetGlContext();
  if (!m_wanted.groundShadows || BodyStencilView::fullRedraw() == 0 || !gl->ColorMask()) {
    return;
  }
  const Casters casters = castersOf(*workspace->View());
  if (casters.structures.empty()) {
    m_shadowStale = true;
    noteShadow(QStringLiteral("none, no body shown"));
    return;
  }
  if (m_shadowStale || casters.signature != m_shadowSignature) {
    m_shadowStale = false;
    m_shadowSignature = casters.signature;
    m_shadowWhy.clear();
    m_shadowMade = makeGroundShadow(workspace, casters, m_shadowWhy);
  }
  if (!m_shadowMade) {
    noteShadow(m_shadowWhy);
    return;
  }
  const occ::handle<Graphic3d_Camera>& camera = workspace->View()->Camera();
  if (camera->IsOrthographic() ? camera->Direction().Z() > -1.0e-6 : camera->Eye().Z() <= m_ground) {
    noteShadow(QStringLiteral("none, the ground is not seen from above"));
    return;
  }
  // The square about its middle, in double precision as far as the camera.
  NCollection_Mat4<double> view = camera->OrientationMatrix();
  Graphic3d_TransformUtils::Translate(view, m_centreX, m_centreY, m_ground);
  NCollection_Mat4<float> placed;
  placed.ConvertFrom(view);
  const NCollection_Mat4<float> place = gl->ProjectionState.Current() * placed;

  const KeptState kept(gl);
  kept.plain();
  kept.set(kDepthClamp, true); // the depth range is the bodies', the square is wider
  kept.set(GL_BLEND, true);
  gl->core15fwd->glBlendFuncSeparate(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA, GL_ZERO, GL_ONE);
  OpenGl_GlCore20* g = gl->core20fwd;
  const GLuint program = m_shadowProgram.id;
  g->glUseProgram(program);
  g->glUniformMatrix4fv(g->glGetUniformLocation(program, "place"), 1, GL_FALSE, place.GetData());
  g->glUniform1f(g->glGetUniformLocation(program, "side"), static_cast<float>(m_side));
  g->glUniform1f(g->glGetUniformLocation(program, "strength"), kShadowStrength);
  g->glUniform1i(g->glGetUniformLocation(program, "shadow"), kept.bind(0, m_shadow));
  gl->core11fwd->glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);
  noteShadow(QStringLiteral("under the bodies at %1 mm").arg(m_ground, 0, 'f', 1));
}

bool ShadingEffects::makeOcclusionTarget(const occ::handle<OpenGl_Context>& gl, int width, int height) {
  if (m_shade != 0 && width == m_shadeWidth && height == m_shadeHeight) {
    return true;
  }
  const KeptState kept(gl);
  OpenGl_GlCore11Fwd* f = gl->core11fwd;
  OpenGl_ArbFBO* fbo = gl->arbFBO;
  if (m_shade == 0) {
    fbo->glGenFramebuffers(1, &m_shade);
    f->glGenTextures(1, &m_shadeTexture);
  }
  kept.bind(0, m_shadeTexture);
  fillTexture(f, kR8, width, height, kUnsignedByte, nullptr, GL_NEAREST);
  fbo->glBindFramebuffer(kFramebuffer, m_shade);
  fbo->glFramebufferTexture2D(kFramebuffer, kColorAttachment0, GL_TEXTURE_2D, m_shadeTexture, 0);
  const bool made =
      fbo->glCheckFramebufferStatus(kFramebuffer) == kFramebufferComplete && f->glGetError() == GL_NO_ERROR;
  m_shadeWidth = made ? width : 0;
  m_shadeHeight = made ? height : 0;
  return made;
}

void ShadingEffects::drawOcclusion(const occ::handle<OpenGl_Workspace>& workspace, unsigned int depth, int width,
                                   int height) {
  const occ::handle<OpenGl_Context>& gl = workspace->GetGlContext();
  if (!canDraw(gl) || !ready(gl, m_occlusionProgram, kViewVertexShader, kOcclusionFragmentShader) ||
      !ready(gl, m_smoothProgram, kViewVertexShader, kSmoothFragmentShader)) {
    noteOcclusion(QStringLiteral("not drawn, it needs OpenGL 3.3"));
    return;
  }
  const Casters casters = castersOf(*workspace->View());
  if (casters.box.IsVoid()) {
    return;
  }
  if (!makeOcclusionTarget(gl, width, height)) {
    noteOcclusion(QStringLiteral("not drawn, the driver could not make its texture"));
    return;
  }
  const auto radius = static_cast<float>(
      kOcclusionReach * casters.box.CornerMin().Distance(casters.box.CornerMax()));
  const NCollection_Mat4<float> projection = gl->ProjectionState.Current();
  const int* viewport = gl->Viewport();
  const float zeroToOne = workspace->View()->Camera()->IsZeroToOneDepth() ? 1.0f : 0.0f;

  const KeptState kept(gl);
  kept.plain();
  OpenGl_GlCore11Fwd* f = gl->core11fwd;
  OpenGl_GlCore20* g = gl->core20fwd;
  const auto draw = [&](GLuint program) {
    g->glUseProgram(program);
    g->glUniformMatrix4fv(g->glGetUniformLocation(program, "projection"), 1, GL_FALSE, projection.GetData());
    g->glUniform4f(g->glGetUniformLocation(program, "viewport"), static_cast<float>(viewport[0]),
                   static_cast<float>(viewport[1]), static_cast<float>(viewport[2]), static_cast<float>(viewport[3]));
    g->glUniform1f(g->glGetUniformLocation(program, "zeroToOne"), zeroToOne);
    g->glUniform1f(g->glGetUniformLocation(program, "radius"), radius);
    g->glUniform1i(g->glGetUniformLocation(program, "depths"), kept.bind(0, depth));
    if (program == m_smoothProgram.id) {
      g->glUniform1i(g->glGetUniformLocation(program, "shade"), kept.bind(1, m_shadeTexture));
    }
    f->glDrawArrays(GL_TRIANGLES, 0, 3);
  };
  gl->arbFBO->glBindFramebuffer(kDrawFramebuffer, m_shade);
  draw(m_occlusionProgram.id);
  // The bodies' samples alone: where the stencil has a number.
  gl->arbFBO->glBindFramebuffer(kDrawFramebuffer, kept.drawnFramebuffer());
  kept.set(GL_STENCIL_TEST, true);
  f->glStencilMask(0x00);
  f->glStencilFunc(GL_NOTEQUAL, 0, 0xFF);
  f->glStencilOp(GL_KEEP, GL_KEEP, GL_KEEP);
  kept.set(GL_BLEND, true);
  gl->core15fwd->glBlendFuncSeparate(GL_ZERO, GL_SRC_COLOR, GL_ZERO, GL_ONE);
  draw(m_smoothProgram.id);
  noteOcclusion(f->glGetError() == GL_NO_ERROR ? QStringLiteral("drawn")
                                               : QStringLiteral("not drawn, the driver reported an error"));
}

void ShadingEffects::release(OpenGl_Context* context) {
  if (context != nullptr && context->arbFBO != nullptr) {
    for (unsigned int* framebuffer : {&m_fromBelow, &m_shade}) {
      if (*framebuffer != 0) {
        context->arbFBO->glDeleteFramebuffers(1, framebuffer);
      }
    }
    if (m_fromBelowDepth != 0) {
      context->arbFBO->glDeleteRenderbuffers(1, &m_fromBelowDepth);
    }
    for (unsigned int* texture : {&m_shadow, &m_shadeTexture}) {
      if (*texture != 0) {
        context->core11fwd->glDeleteTextures(1, texture);
      }
    }
  }
  for (Program* program : {&m_shadowProgram, &m_occlusionProgram, &m_smoothProgram}) {
    if (context != nullptr && context->core20fwd != nullptr && program->id != 0) {
      context->core20fwd->glDeleteProgram(program->id);
    }
    *program = Program();
  }
  m_fromBelow = 0;
  m_fromBelowDepth = 0;
  m_shade = 0;
  m_shadow = 0;
  m_shadeTexture = 0;
  m_shadeWidth = 0;
  m_shadeHeight = 0;
  m_shadowMade = false;
  m_shadowStale = true;
}

GroundShadowObject::GroundShadowObject(std::shared_ptr<BodyStencilFrame> frame) : m_frame(std::move(frame)) {
  SetInfiniteState(true); // never culled, as BodyStencilFinisher
}

void GroundShadowObject::Compute(const occ::handle<PrsMgr_PresentationManager>&,
                                 const occ::handle<Prs3d_Presentation>& presentation, const int) {
  presentation->SetInfiniteState(true); // as BodyStencilFinisher::Compute
  const occ::handle<OpenGl_Group> group = occ::handle<OpenGl_Group>::DownCast(presentation->NewGroup());
  if (!group.IsNull()) {
    group->AddElement(new GroundShadowElement(m_frame));
  }
}

} // namespace mitcad
