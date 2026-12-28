// SPDX-License-Identifier: MIT
#pragma once

// The memory guard's refusals in the application (mitcad#7468): while an
// OpeningDesign lives, the commands its thread gives the model open a
// design, and a refusal of one says so; set_memory_refusal_log takes the
// figures of each refusal to the log.

#include "bridge/memory.hpp"

namespace mitcad {

using bridge::OpeningDesign;
using bridge::set_memory_refusal_log;

} // namespace mitcad
