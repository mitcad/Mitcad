// SPDX-License-Identifier: MIT
#include "view/InstancedCopies.hpp"

#include <utility>

#include <Graphic3d_TypeOfConnection.hxx>
#include <PrsMgr_Presentation.hxx>

#include "view/MeshShading.hpp"
#include "view/ViewEdges.hpp"

namespace mitcad {

InstancedCopy::InstancedCopy(const occ::handle<AIS_Shape>& shared, std::shared_ptr<const ViewEdges> edges,
                             std::shared_ptr<const MeshShading> meshShading)
    : AIS_Shape(shared->Shape()), m_shared(shared), m_edges(std::move(edges)),
      m_meshShading(std::move(meshShading)) {
  myDrawer->SetLink(m_shared->Attributes());
}

void InstancedCopy::SetContext(const occ::handle<AIS_InteractiveContext>& context) {
  AIS_Shape::SetContext(context);
  // AIS_InteractiveObject::SetContext links the attributes to the
  // context's defaults; the shared object's link to them.
  if (!context.IsNull()) {
    myDrawer->SetLink(m_shared->Attributes());
  }
}

void InstancedCopy::Compute(const occ::handle<PrsMgr_PresentationManager>& manager,
                            const occ::handle<Prs3d_Presentation>& presentation, const int mode) {
  // As AIS_ConnectedInteractive draws its reference: the presentation is
  // connected to the shared object's of the same mode, computed once for
  // every copy.
  presentation->Clear(false);
  presentation->DisconnectAll(Graphic3d_TOC_DESCENDANT);
  if (!m_shared->HasInteractiveContext()) {
    m_shared->SetContext(GetContext());
  }
  manager->Connect(this, m_shared, mode, mode);
  const occ::handle<PrsMgr_Presentation> shared = manager->Presentation(m_shared, mode);
  if (!shared.IsNull() && shared->MustBeUpdated()) {
    manager->Update(m_shared, mode);
  }
  presentation->ReCompute();
}

void InstancedCopy::ComputeSelection(const occ::handle<SelectMgr_Selection>& selection, const int mode) {
  // The owners the shared object's class makes (FineEdges, ShadedMeshBody,
  // ColoredMeshBody), with the copy as their object.
  AIS_Shape::ComputeSelection(selection, mode);
  if (m_edges) {
    dropSmoothSeams(selection, *m_edges);
    drawOwnersFrom(selection, m_edges);
  } else if (m_meshShading) {
    highlightFacesFromCopies(selection, *m_meshShading);
  }
}

} // namespace mitcad
