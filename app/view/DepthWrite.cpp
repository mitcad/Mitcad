// SPDX-License-Identifier: MIT
#include "DepthWrite.hpp"

#include <utility>

#include <OpenGl_Context.hxx>
#include <OpenGl_Element.hxx>
#include <OpenGl_GlCore11Fwd.hxx>
#include <OpenGl_Group.hxx>
#include <OpenGl_Workspace.hxx>

namespace mitcad {
namespace {

// Not a fill (IsFillDrawMode, OpenGl_Element's false): OCCT leaves it out of
// its pass of the see-through parts, which writes no depth of its own.
class DepthWriteElement final : public OpenGl_Element {
public:
  // Without `off`: the layer's depth writes as they were.
  explicit DepthWriteElement(std::shared_ptr<const bool> off) : m_off(std::move(off)) {}

  void Render(const occ::handle<OpenGl_Workspace>& workspace) const override {
    const bool writes = workspace->UseDepthWrite() && !(m_off && *m_off);
    workspace->GetGlContext()->core11fwd->glDepthMask(writes ? GL_TRUE : GL_FALSE);
  }
  void Release(OpenGl_Context*) override {}

private:
  std::shared_ptr<const bool> m_off;
};

bool addElement(const occ::handle<Graphic3d_Group>& group, std::shared_ptr<const bool> off) {
  const occ::handle<OpenGl_Group> drawn = occ::handle<OpenGl_Group>::DownCast(group);
  if (drawn.IsNull()) {
    return false;
  }
  drawn->AddElement(new DepthWriteElement(std::move(off))); // the group's own
  return true;
}

} // namespace

bool stopDepthWrites(const occ::handle<Graphic3d_Group>& group, std::shared_ptr<const bool> off) {
  return addElement(group, std::move(off));
}

void restoreDepthWrites(const occ::handle<Graphic3d_Group>& group) { addElement(group, nullptr); }

} // namespace mitcad
