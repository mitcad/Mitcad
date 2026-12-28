# SPDX-License-Identifier: MIT
# Heavy fixture setups labelled node-only (mitcad#7357, mitcad#5268). A test
# that other tests need as their fixture runs on the machine of the check
# runs, in every check, beside the next bundle's build there; one labelled
# node-only goes to a cluster node like any other test (mitcad#7329), and
# what it saves is in the build tree, which the hosts share. On the machine of
# the check runs the first took 35 to 86 s with the same CPU time throughout
# (59 to 68 s), and the second 53 to 60 s; its script's round trip on a node
# took 33 s. Without cluster nodes the label changes nothing.
#
# Deferred to the end of tools/cli/CMakeLists.txt, as a test may be declared
# after these files are included.
function(mitcad_fixture_setups_on_nodes)
  foreach(setup cli.drawing_shaft_outlines_reported.browser-1 cli.simulation_lightest)
    if(TEST ${setup})
      set_property(TEST ${setup} APPEND PROPERTY LABELS node-only)
    endif()
  endforeach()
endfunction()
cmake_language(DEFER CALL mitcad_fixture_setups_on_nodes)
