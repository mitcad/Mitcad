// SPDX-License-Identifier: MIT
#pragma once

// The words of a fillet's or chamfer's refusal where it is wider than a
// face beside its edge (dressup.cpp).

#include <string>
#include <vector>

#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// A fillet's `result` of the sets on `given` that still has selected edges
// sharp between the two faces they lay between (mitcad#5276): throws the
// fillet's failure in words (std::runtime_error, "fillet failed; " and the
// placed error: the face the roundings of two edges reach across where
// there is one, the largest radius that fits both, the edges left sharp);
// returns where every selected edge was rounded. The fillet checks its
// result with it; for its tests too.
void refuse_fillet_edges_left_sharp(const Shape& given, const std::vector<FilletSet>& sets, const Shape& result);

// The refusal of a dressup wider than a face beside its edge: `where`, the
// narrow face's words (overflow_failure), after the opening clause of the
// kernel's error `kernel` ("fillet failed; ", "chamfer: "), the kernel's
// own text in the detail only; the person never reads the kernel's raw
// text first (mitcad#4111). The refusal of a convex and a concave dressup
// meeting in a sharp corner (mitcad#3385, mitcad#3776) stands as it is.
std::string worded_failure(const std::string& kernel, const std::string& where);

// How many whole chamfers the errors of chamfers on this thread have built
// so far with another corner type, to say in their words which corner type
// builds it (mitcad#1238): only where a bevel of the chamfer met a vertex
// its corner type shapes and the error's words are read (mitcad#4875).
// For tests and traces.
int corner_type_tries();

// While it lives, the "dressup-trace:" lines of the steps of the fillets
// and chamfers this thread builds (dressup.cpp's: chamfer_trace,
// fillet_trace and the tries round a failure; node_dressup.cpp's tube node
// and blend.cpp's conic re-cut lines; without that prefix), the
// lines MITCAD_DRESSUP_TRACE prints on standard error, whether that is set
// or not: the steps a test sees, such as the corner types a chamfer's
// error left out (mitcad#5148). The innermost one living collects them.
// For tests and probes.
class DressupTraceLines {
public:
  DressupTraceLines();
  ~DressupTraceLines();
  DressupTraceLines(const DressupTraceLines&) = delete;
  DressupTraceLines& operator=(const DressupTraceLines&) = delete;

  const std::vector<std::string>& lines() const { return m_lines; }

private:
  std::vector<std::string> m_lines;
  std::vector<std::string>* m_previous;
};

} // namespace mitcad::geometry::detail
