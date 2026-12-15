# SPDX-License-Identifier: MIT
# A profile that tapers to a cusp (mitcad#4691) and a free-form rounding
# chain whose lost inputs no longer veto its history step's proof
# (mitcad#4812; f3d-cusp-profile-rounding-chain-test.cmake), the design
# found by its content id in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS:
# Extrude8 and Fillet17 verified with their inputs read; skipped without
# the design.
add_test(NAME cli.f3d_cusp_profile_rounding_chain
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-cusp-profile-rounding-chain-test.cmake")
set_tests_properties(cli.f3d_cusp_profile_rounding_chain PROPERTIES TIMEOUT 1200
  SKIP_REGULAR_EXPRESSION "f3d cusp profile rounding chain: skipped")
