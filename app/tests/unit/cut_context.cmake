# SPDX-License-Identifier: MIT
# A cut's context seen where it places the cut's component (mitcad#5413):
# a root feature on a linked design's sketch at the root's empty path, a
# sub-component's own and edited-in-place profiles at their occurrence,
# and stored scopes saved with the profile's occurrence beside the root
# repaired, explicit own targets with them. Plain Qt Core.
target_sources(test_app PRIVATE tests/cut_context.cpp commands/CutContext.cpp commands/CutContext.hpp)
