# SPDX-License-Identifier: MIT
# A design opened with its links as saved (mitcad#4331, GitHub
# mitcad/Mitcad#1500; link-update-pending-test.py), the changed linked file
# beside the design: the report's five commands with run --keep-links give
# link_update_preview's "updated" and the links query's "changed": true,
# with no update warning and the design file untouched, while the default
# opening still takes the changed file; a linked box whose hole a joint
# uses, the hole gone from the file: the preview lists the joint in
# "broken", update_link with hold_if_breaking holds (run --answers shows
# "held": true and the joint) and --save writes the design unchanged. The
# linked file renamed (mitcad#7826): missing_links lists it, set_link_path
# gives the link the new path with the joint, a component pattern and a
# sketch projection as they were, one undo takes it back, and a design
# without the hole is held.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.link_update_pending
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/link-update-pending-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/link-update-pending")
  set_tests_properties(cli.link_update_pending PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
