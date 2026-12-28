# SPDX-License-Identifier: MIT
# Shell Inside, Sharp, 2, 1 and 0.8 mm, of a solid loft along two rails from
# a section with a blunt trailing edge to one with a sharp one, the blunt end
# removed (mitcad#7296, GitHub mitcad/Mitcad#2021): the narrow side faces
# between the two large ones run on smoothly from them at the far end. Each
# wall one valid solid well within the time limit, the outside unchanged, the
# inside the wall away; the 2 mm wall also with every offset of the kernel
# refused, built from the moved faces intersected with one another; and
# cancelled while it runs, which stops it. The shell's steps are traced
# (MITCAD_SHELL_TRACE).
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_loft_blunt_to_sharp_edge.cpp)
foreach(part IN ITEMS wall_2 wall_1 wall_0_8 wall_2_between_moved_faces wall_2_cancelled)
  add_test(NAME geometry.shell_loft_blunt_to_sharp_edge.${part}
           COMMAND test_geometry_loft_shell shell_loft_blunt_to_sharp_edge ${part})
  set_tests_properties(geometry.shell_loft_blunt_to_sharp_edge.${part} PROPERTIES TIMEOUT 400
                       ENVIRONMENT "MITCAD_SHELL_TRACE=1")
endforeach()
