# SPDX-License-Identifier: MIT
# Paths along curves of another component in the Pipe, Sweep and Loft panels
# (mitcad#5438, mitcad#5456): a rail or centre line picked in another
# component's occurrence linked from there, the active component's own
# curves and edges not; on edit the picks back where their links were made;
# an edited Sweep's or Loft's auxiliary curve keeping its saved link. Plain
# Qt Core (framework/Selection.cpp is in test_app already, and so are
# commands/CutContext.cpp and commands/MoveTarget.cpp, which say where the
# links lead, mitcad#6471: cut_context.cmake, move_target.cmake).
target_sources(test_app PRIVATE tests/path_links_edit.cpp commands/PathLinks.cpp commands/PathLinks.hpp)
