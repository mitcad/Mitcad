# SPDX-License-Identifier: MIT
# A probe, not registered as a test (mitcad#4550): the shell cavity's inward
# offset of a body it wrote with MITCAD_SHELL_DUMP (cavity-offset-input),
# as the cavity runs it, as unified and as healed: done or its error, the
# body's faces and the faults the checker finds, printed. Built only for a
# diagnosis run configured with -DMITCAD_SHELL_CAVITY_PROBE=ON; the normal
# build and the checks leave it out.
if(MITCAD_SHELL_CAVITY_PROBE)
  target_sources(test_geometry_loft_shell PRIVATE tests/probe_shell_cavity_offset.cpp)
endif()
