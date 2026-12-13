# SPDX-License-Identifier: MIT
# A probe, not registered as a test (mitcad#4498, GitHub #1574): Shell and
# Offset Face on a reporter's slab of a domed cylinder, read from a body
# written by mitcad-cli export; the kernel's thick solid, the points the
# shell's check of closed openings takes, the shell and the offsets,
# printed.
target_sources(test_geometry_loft_shell PRIVATE tests/probe_shell_split_dome_slab.cpp)
