// SPDX-License-Identifier: MIT
// The simulation's preference (mitcad#3282, app/COMMANDS.md "The Simulate
// workspace: the GPU"): whether the solver may use the GPU. A setting of this
// machine (simulate/gpu), on by default; Preferences' General page changes
// it, and every solve passes it on as solve_simulation_study's `gpu`. The
// solver still keeps small models and the direct solver on the CPU. Plain
// Qt Core.
#pragma once

namespace mitcad::simulate {

// Whether the solver may use the GPU.
bool gpuAllowed();

// Saves it.
void setGpuAllowed(bool on);

} // namespace mitcad::simulate
