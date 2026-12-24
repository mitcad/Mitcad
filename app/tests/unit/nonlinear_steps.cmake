# SPDX-License-Identifier: MIT
# Nonlinear results in the Simulate workspace (mitcad#3279): the load steps'
# labels, the convergence history's and the curve's lines and the
# animation over the steps: plain Qt Core.
target_sources(test_app PRIVATE tests/nonlinear_steps.cpp simulate/NonlinearSteps.cpp simulate/NonlinearSteps.hpp)
