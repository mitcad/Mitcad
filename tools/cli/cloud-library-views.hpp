// SPDX-License-Identifier: MIT
#pragma once

// mitcad-cli cloud command: `library_submit` with "make_views": true
// (cloud-library-views.cpp; mitcad#8141).

#include <string>

#include "mitcad_bridge/lib.h"

namespace mitcad::cli {

// Whether the command `json` is a `library_submit` that asks for its
// components' 3D views to be made here.
bool makes_library_views(const std::string& json);

// Sends the library with the 3D views of its components, made here for the
// designs that `library_views` names; the answer, `library_submit`'s, or that
// of `library_views` when it is refused. A component whose view cannot be
// made is sent without it, and the answer says why.
std::string submit_with_library_views(const std::string& json, const mitcad::SyncControl& control);

} // namespace mitcad::cli
