// SPDX-License-Identifier: MIT
#pragma once

#include <memory>

#include <Graphic3d_Group.hxx>
#include <Standard_Handle.hxx>

namespace mitcad {

// Triangles or lines that leave no trace in the depth buffer (mitcad#6673):
// the hidden edges' dashes, whose layer has no depth test but writes depth
// all the same (view/HiddenEdgeLines.cpp), and a Draft Analysis' classes. A
// fill lifted off the faces it colors hides the lines drawn later at those
// faces, the bodies' edges, when its own depth is kept: they showed as dots
// where the fill's triangles dip under them. OCCT turns a whole layer's
// depth writes off only, and a layer without them parts the layers around
// it for picking; this turns them off between two elements of one group.
//
// From here on `group`'s elements write no depth while `*off` is true (read
// at each frame); restoreDepthWrites() after them puts it back. False, and
// nothing added, when the group is not OpenGL's.
bool stopDepthWrites(const occ::handle<Graphic3d_Group>& group, std::shared_ptr<const bool> off);
void restoreDepthWrites(const occ::handle<Graphic3d_Group>& group);

} // namespace mitcad
