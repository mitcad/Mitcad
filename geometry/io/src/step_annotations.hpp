// SPDX-License-Identifier: MIT
#pragma once

// The entities of a STEP AP242 file's 3D annotations (mitcad#7236; see
// mitcad/io/step_annotation.hpp).

#include <cstddef>
#include <optional>
#include <string>
#include <vector>

#include <Message_ProgressRange.hxx>
#include <Standard_Handle.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Shape.hxx>
#include <XSControl_WorkSession.hxx>

#include "mitcad/io/body.hpp"
#include "mitcad/io/step_annotation.hpp"

namespace mitcad::io::detail {

// The annotations of one definition of a component tree with the shapes
// they are about, as those went into the document.
struct AnnotatedPart {
  std::size_t definition = 0;
  // By StepPick::body.
  std::vector<TopoDS_Shape> bodies;
  const std::vector<StepAnnotation>* annotations = nullptr;
  // Where the part puts the bodies: a picture is given in the bodies'
  // coordinates and moves with them.
  TopLoc_Location moved;
};

// Adds the entities of the annotations to the model of a session whose
// shapes are transferred. `unit_mm` is the length of the file's unit.
// Returns the annotations that did not become data.
std::vector<StepUnwritten> add_annotations(const occ::handle<XSControl_WorkSession>& session,
                                           const std::vector<AnnotatedPart>& parts,
                                           const std::vector<StepView>& views, double unit_mm);

// An annotation as a file has it, before its bodies are known: its picks
// are shapes of the transfer.
struct FileAnnotation {
  StepAnnotation annotation;
  std::vector<TopoDS_Shape> a;
  std::vector<TopoDS_Shape> b;
  // The feature it is about, and the dimension a frame stands under (an
  // index among the file's annotations).
  const Standard_Transient* aspect = nullptr;
  std::optional<std::size_t> on;
};

struct FileAnnotations {
  std::vector<FileAnnotation> annotations;
  StepAnnotationReport report;
};

// Reads the annotations of a session whose file is transferred. Throws
// Cancelled when the range breaks.
FileAnnotations read_annotations(const occ::handle<XSControl_WorkSession>& session,
                                 const Message_ProgressRange& range);

// The file's annotations that are on faces or edges of `bodies`, with
// picks on them; one on a part that the bodies have several copies of comes
// once for each copy, one about several bodies of a part once. Marks those
// placed in `found` (by the file's order).
std::vector<StepAnnotation> annotations_on(const FileAnnotations& file, const std::vector<Body>& bodies,
                                           std::vector<bool>& found);

} // namespace mitcad::io::detail
