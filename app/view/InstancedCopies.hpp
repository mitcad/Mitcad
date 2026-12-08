// SPDX-License-Identifier: MIT
#pragma once

#include <memory>

#include <AIS_InteractiveContext.hxx>
#include <AIS_MultipleConnectedInteractive.hxx>
#include <AIS_Shape.hxx>
#include <Prs3d_Presentation.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <SelectMgr_Selection.hxx>

namespace mitcad {

class MeshShading;
class ViewEdges;

// The copies of a component's body drawn instanced (mitcad#3742): the
// copies of one body in one look share one presentation, computed once for
// the body (its vertex buffers, its lines), and each copy draws it with its
// own placement, as OCCT's connected presentations do (the copy's structure
// is connected to the shared one and draws its groups; it has none of its
// own). The copies of a set are the children of one InstancedSet, which is
// the one object the view displays for them.
//
// A copy is an AIS_Shape of the body's shape, so that the view's picks,
// placements and highlights treat it as any body: a pick names the copy (its
// own selection, computed from its shape as the body's own object computes
// it, with the same owners: smooth seams left out and the hover drawn from
// the fine edges or the mesh body's copies), and a shadow of its
// presentation (the selection's and the Browser's hover) draws the shared
// groups with its placement. Its look is the shared presentation's: a copy
// that is to look otherwise is drawn by an object of its own instead.
class InstancedCopy : public AIS_Shape {
  DEFINE_STANDARD_RTTI_INLINE(InstancedCopy, AIS_Shape)
public:
  // `edges` and `meshShading` as the shared presentation's object has them
  // (FineEdges, ShadedMeshBody or ColoredMeshBody), for the copy's owners.
  InstancedCopy(const occ::handle<AIS_Shape>& shared, std::shared_ptr<const ViewEdges> edges,
                std::shared_ptr<const MeshShading> meshShading);

  const occ::handle<AIS_Shape>& shared() const { return m_shared; }

  // Its attributes fall back to the shared object's (its deflection, its
  // automatic triangulation), not the context's defaults.
  void SetContext(const occ::handle<AIS_InteractiveContext>& context) override;

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>& manager,
               const occ::handle<Prs3d_Presentation>& presentation, const int mode) override;
  void ComputeSelection(const occ::handle<SelectMgr_Selection>& selection, const int mode) override;

private:
  occ::handle<AIS_Shape> m_shared;
  std::shared_ptr<const ViewEdges> m_edges;
  std::shared_ptr<const MeshShading> m_meshShading;
};

// The one displayed object of a set of instanced copies: no presentation and
// no picks of its own; its children, the copies, have them. Displaying it
// displays them; a copy that leaves the set is removed from the context and
// from its children, one that joins is added to them and displayed.
class InstancedSet : public AIS_MultipleConnectedInteractive {
  DEFINE_STANDARD_RTTI_INLINE(InstancedSet, AIS_MultipleConnectedInteractive)
public:
  InstancedSet() = default;

protected:
  // The copies compute their own selections when their modes are
  // activated; the set computes none for them.
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}
};

} // namespace mitcad
