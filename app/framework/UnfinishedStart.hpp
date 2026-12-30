// SPDX-License-Identifier: MIT
#pragma once

namespace mitcad::unfinished {

// Says to the model whether the program was started with --experimental, and
// reads what this run hides from the one list (Unfinished.hpp). Once, at the
// start, before the first window and the first design. Logs "Experimental: on"
// ("off, hidden: <feature, feature>").
void start(bool experimental);

} // namespace mitcad::unfinished
