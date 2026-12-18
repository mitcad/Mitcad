// SPDX-License-Identifier: MIT
#include "BodyStencil.hpp"

#include <algorithm>
#include <utility>

#include <Graphic3d_Group.hxx>
#include <Graphic3d_Layer.hxx>
#include <NCollection_List.hxx>
#include <OpenGl_ArbFBO.hxx>
#include <OpenGl_Context.hxx>
#include <OpenGl_Element.hxx>
#include <OpenGl_GlCore11Fwd.hxx>
#include <OpenGl_Group.hxx>
#include <OpenGl_RenderFilter.hxx>
#include <QDebug>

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

} // namespace

bool BodyStencilFrame::begin(const occ::handle<OpenGl_Workspace>& workspace) {
  const unsigned int redraw = BodyStencilView::fullRedraw();
  if (redraw == 0) {
    return false;
  }
  if (redraw == m_serial) {
    // Open, or finished (the immediate layers after it draw as before).
    return m_open && m_usable;
  }
  // A new redraw's first body structure: a frame left open by an earlier
  // redraw (no finisher drawn in it) is dropped with its structures.
  m_open = true;
  m_usable = false;
  m_serial = redraw; // never 0, a structure's "never noted"
  m_faces.clear();
  m_edges.clear();
  m_keptSerial = 0; // kept again by this frame's finish
  m_keptView = nullptr;
  const occ::handle<OpenGl_Context>& gl = workspace->GetGlContext();
  if (gl->arbFBO == nullptr || gl->arbFBOBlit == nullptr) {
    note(QStringLiteral("with the faces' offset (the driver cannot copy a depth buffer)"));
    return false;
  }
  const GLint framebuffer = drawnFramebuffer(gl);
  if (attachmentParameter(gl, framebuffer, true, GL_FRAMEBUFFER_ATTACHMENT_STENCIL_SIZE) <= 0) {
    note(QStringLiteral("with the faces' offset (no stencil buffer)"));
    return false;
  }
  m_usable = true;
  OpenGl_GlCore11Fwd* f = gl->core11fwd;
  f->glStencilMask(0xFF);
  f->glClearStencil(0);
  f->glClear(GL_STENCIL_BUFFER_BIT);
  return true;
}

void BodyStencilFrame::drawn(const BodyStencilPart* part, bool edges) {
  if (!m_open || part->noted == m_serial) {
    return;
  }
  part->noted = m_serial;
  (edges ? m_edges : m_faces).push_back(part);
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
  if (!m_usable || m_edges.empty() || !gl->ColorMask()) {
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
  // them only over their own faces).
  QString why;
  const bool copied = copyDepth(gl, m_depth, false, GL_DEPTH_BUFFER_BIT, why);
  if (!copied) {
    note(QStringLiteral("with the faces' offset (%1)").arg(why));
  } else {
    f->glDepthMask(GL_TRUE);
    f->glDepthFunc(GL_LEQUAL);
    // The bodies' faces again, into the depth alone, with kOtherFactor of
    // a pixel's slope (nearer by 0.3 of it) and kOtherUnits depth steps: OCCT's record of
    // the offset is the faces' own (their
    // aspect then changes nothing), OpenGL's the small one.
    const bool colors = gl->SetColorMask(false);
    for (const BodyStencilPart* faces : m_faces) {
      gl->SetPolygonOffset(faces->facesOffset());
      f->glPolygonOffset(kOtherFactor, kOtherUnits);
      faces->renderPlain(workspace);
    }
    const Graphic3d_PolygonOffset applied = gl->PolygonOffset();
    f->glPolygonOffset(applied.Factor, applied.Units);
    gl->SetColorMask(colors);
  }
  // The edges where another body's face is the nearest, or none: in front
  // of that depth (strictly: a body's edges drawn here stay under what was
  // drawn over them at their depth before). A selection's shadow of them,
  // listed after them (drawn after them in the first pass), passes at the
  // depth they wrote, so that it covers them here as in the first pass
  // (mitcad#5393).
  f->glEnable(GL_STENCIL_TEST);
  f->glStencilMask(0x00);
  f->glStencilOp(GL_KEEP, GL_KEEP, GL_KEEP);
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
  f->glDisable(GL_STENCIL_TEST);
  f->glStencilMask(0xFF);
  // For the highlights' second pass in the immediate layers (mitcad#5399):
  // the faces once more, nearer by highlightFactor of a pixel's slope for
  // their widest line, and that depth kept with the bodies' numbers (the
  // stencil test is off: the numbers stay as the first pass wrote them).
  if (copied && m_keepWanted) {
    f->glDepthMask(GL_TRUE);
    f->glDepthFunc(GL_LEQUAL);
    const bool colors = gl->SetColorMask(false);
    const float factor = highlightFactor(m_keptLineWidth);
    for (const BodyStencilPart* faces : m_faces) {
      gl->SetPolygonOffset(faces->facesOffset());
      f->glPolygonOffset(factor, kOtherUnits);
      faces->renderPlain(workspace);
    }
    const Graphic3d_PolygonOffset applied = gl->PolygonOffset();
    f->glPolygonOffset(applied.Factor, applied.Units);
    gl->SetColorMask(colors);
    QString notKept;
    if (copyDepth(gl, m_kept, false, GL_DEPTH_BUFFER_BIT | GL_STENCIL_BUFFER_BIT, notKept)) {
      m_keptSerial = m_serial;
      m_keptView = workspace->View();
    } else {
      noteHighlights(QStringLiteral("with the faces' offset (%1)").arg(notKept));
    }
  }
  f->glDepthFunc(static_cast<GLenum>(depthFunc));
  f->glDepthMask(depthMask);
  // The faces' depth as it was, for everything drawn after.
  const bool restored = copied && copyDepth(gl, m_depth, true, GL_DEPTH_BUFFER_BIT, why);
  if (restored) {
    note(QStringLiteral("at the faces' own depth"));
  } else if (copied) {
    note(QStringLiteral("with the faces' offset (%1)").arg(why));
  }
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
    if (format.internal == copy.failedFormat) {
      why = QStringLiteral("the depth buffer could not be copied");
      return false;
    }
    if (copy.framebuffer == 0) {
      fbo->glGenFramebuffers(1, &copy.framebuffer);
      fbo->glGenRenderbuffers(1, &copy.renderbuffer);
      copy.width = 0;
    }
    if (x1 != copy.width || y1 != copy.height || samples != copy.samples || format.internal != copy.format) {
      GLint renderbuffer = 0;
      f->glGetIntegerv(GL_RENDERBUFFER_BINDING, &renderbuffer);
      fbo->glBindRenderbuffer(GL_RENDERBUFFER, copy.renderbuffer);
      fbo->glRenderbufferStorageMultisample(GL_RENDERBUFFER, samples, format.internal, x1, y1);
      fbo->glBindRenderbuffer(GL_RENDERBUFFER, static_cast<GLuint>(renderbuffer));
      fbo->glBindFramebuffer(GL_FRAMEBUFFER, copy.framebuffer);
      fbo->glFramebufferRenderbuffer(GL_FRAMEBUFFER, GL_DEPTH_STENCIL_ATTACHMENT, GL_RENDERBUFFER, 0);
      fbo->glFramebufferRenderbuffer(GL_FRAMEBUFFER, format.stencil ? GL_DEPTH_STENCIL_ATTACHMENT : GL_DEPTH_ATTACHMENT,
                                     GL_RENDERBUFFER, copy.renderbuffer);
      f->glDrawBuffer(GL_NONE);
      f->glReadBuffer(GL_NONE);
      const GLenum status = fbo->glCheckFramebufferStatus(GL_FRAMEBUFFER);
      fbo->glBindFramebuffer(GL_READ_FRAMEBUFFER, static_cast<GLuint>(read));
      fbo->glBindFramebuffer(GL_DRAW_FRAMEBUFFER, static_cast<GLuint>(draw));
      if (status != GL_FRAMEBUFFER_COMPLETE) {
        copy.width = 0;
        copy.failedFormat = format.internal;
        why = QStringLiteral("the depth buffer could not be copied");
        return false;
      }
      copy.width = x1;
      copy.height = y1;
      copy.samples = samples;
      copy.format = format.internal;
    }
  } else if (copy.width == 0 || format.internal != copy.format || samples != copy.samples || x1 > copy.width ||
             y1 > copy.height) {
    // Nothing held, or not of the drawn framebuffer's format, samples and
    // size (a blit between them would fail).
    why = QStringLiteral("the depth buffer could not be put back");
    return false;
  }
  // A blit honours the scissor test: off for it.
  const bool scissor = f->glIsEnabled(GL_SCISSOR_TEST) == GL_TRUE;
  if (scissor) {
    f->glDisable(GL_SCISSOR_TEST);
  }
  // Errors left from before are not this copy's.
  for (int i = 0; i < 8 && f->glGetError() != GL_NO_ERROR; ++i) {
  }
  fbo->glBindFramebuffer(GL_READ_FRAMEBUFFER, back ? copy.framebuffer : static_cast<GLuint>(draw));
  fbo->glBindFramebuffer(GL_DRAW_FRAMEBUFFER, back ? static_cast<GLuint>(draw) : copy.framebuffer);
  gl->arbFBOBlit->glBlitFramebuffer(x0, y0, x1, y1, x0, y0, x1, y1, static_cast<GLbitfield>(bits), GL_NEAREST);
  const bool copied = f->glGetError() == GL_NO_ERROR;
  fbo->glBindFramebuffer(GL_READ_FRAMEBUFFER, static_cast<GLuint>(read));
  fbo->glBindFramebuffer(GL_DRAW_FRAMEBUFFER, static_cast<GLuint>(draw));
  if (scissor) {
    f->glEnable(GL_SCISSOR_TEST);
  }
  if (!copied) {
    copy.failedFormat = copy.format;
    why = back ? QStringLiteral("the depth buffer could not be put back")
               : QStringLiteral("the depth buffer could not be copied");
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
  }
  copy.framebuffer = 0;
  copy.renderbuffer = 0;
  copy.width = 0;
  copy.height = 0;
  copy.samples = -1;
  copy.format = 0;
}

void BodyStencilFrame::release(OpenGl_Context* context) {
  releaseCopy(context, m_depth);
  releaseCopy(context, m_kept);
  releaseCopy(context, m_highlightDepth);
  m_keptSerial = 0;
  m_keptView = nullptr;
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

void BodyStencilFrame::noteHighlights(const QString& state) {
  if (state == m_notedHighlights) {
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
                                   const std::shared_ptr<BodyStencilFrame>& frame) {
  m_role = role;
  m_id = id;
  m_facesOffset = facesOffset;
  m_frame = role == Role::None ? nullptr : frame;
}

void BodyStencilPart::renderInFrame(const Graphic3d_CStructure& structure, BodyStencilFrame* frame,
                                    const occ::handle<OpenGl_Workspace>& workspace) const {
  const occ::handle<OpenGl_Context>& gl = workspace->GetGlContext();
  const Role part = role();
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
      !frame->begin(workspace)) {
    renderPlain(workspace);
    return;
  }
  OpenGl_GlCore11Fwd* f = gl->core11fwd;
  f->glEnable(GL_STENCIL_TEST);
  if (part == Role::Faces) {
    // Its number where its faces are the nearest.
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

void BodyStencilStructure::Render(const occ::handle<OpenGl_Workspace>& workspace) const {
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
  // shadow of its faces keeps their depth without a role (OCCT draws it
  // with their aspect's fill offset), and a shadow in another layer (the
  // Browser's hover) is drawn as before.
  return m_body->role() == Role::Edges && ZLayer() == m_body->ZLayer() ? Role::Edges : Role::None;
}

void BodyStencilShadow::Render(const occ::handle<OpenGl_Workspace>& workspace) const {
  renderInFrame(*this, m_body->frame(), workspace);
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
// immediate layers alone), and the number the next one takes.
unsigned int g_fullRedraw = 0;
unsigned int g_pass = 0;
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
  g_fullRedraw = nextRedraw();
  g_pass = g_fullRedraw;
  m_lastFullRedraw = g_fullRedraw;
  const auto restore = [outerFull, outerPass] {
    g_fullRedraw = outerFull;
    g_pass = outerPass;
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
  g_fullRedraw = 0;
  g_pass = nextRedraw();
  const auto restore = [outerFull, outerPass] {
    g_fullRedraw = outerFull;
    g_pass = outerPass;
  };
  try {
    OpenGl_View::RedrawImmediate();
  } catch (...) {
    restore();
    throw;
  }
  restore();
}

unsigned int BodyStencilView::fullRedraw() { return g_fullRedraw; }

unsigned int BodyStencilView::pass() { return g_pass; }

BodyStencilFinisher::BodyStencilFinisher(std::shared_ptr<BodyStencilFrame> frame, bool highlights)
    : m_frame(std::move(frame)), m_highlights(highlights) {
  // Never culled (OCCT draws an infinite structure always). It has no
  // bounds: OCCT's fit takes the middle of an infinite structure's box.
  SetInfiniteState(true);
}

void BodyStencilFinisher::Compute(const occ::handle<PrsMgr_PresentationManager>&,
                                  const occ::handle<Prs3d_Presentation>& presentation, const int) {
  const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
  // No bounds (see the constructor): an infinite structure's group is not
  // empty without them.
  const occ::handle<OpenGl_Group> glGroup = occ::handle<OpenGl_Group>::DownCast(group);
  if (!glGroup.IsNull()) {
    glGroup->AddElement(new FinishElement(m_frame, m_highlights));
  }
}

} // namespace mitcad
