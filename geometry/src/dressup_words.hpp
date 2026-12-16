// SPDX-License-Identifier: MIT
#pragma once

// The words of a fillet's or chamfer's refusal where it is wider than a
// face beside its edge (dressup.cpp).

#include <string>

namespace mitcad::geometry::detail {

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

} // namespace mitcad::geometry::detail
