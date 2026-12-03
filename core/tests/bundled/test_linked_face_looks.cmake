# SPDX-License-Identifier: MIT
# Painted faces of a linked design with the real kernel (mitcad#2926,
# mitcad#2940): two boxes with holes, four faces painted in the source;
# linked plainly, with options and with its components, each painted face
# shows its appearance on the same face of the linked body, found by its
# centre. One ctest per part.
target_sources(test_core_bridge PRIVATE tests/test_linked_face_looks.cpp)
foreach(part IN ITEMS linked options tree)
  add_test(NAME core.linked_face_looks.${part} COMMAND test_core_bridge linked_face_looks ${part})
  set_tests_properties(core.linked_face_looks.${part} PROPERTIES TIMEOUT 300)
endforeach()
