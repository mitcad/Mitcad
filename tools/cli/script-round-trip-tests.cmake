# SPDX-License-Identifier: MIT
# Every CLI script's design exported as a script and replayed (mitcad#2245):
# cli.script_round_trip.<script> runs `mitcad-cli export-script <script>
# --check`, which builds the design with the script, exports its timeline
# (export_script), replays the export on a new document and compares the
# two: the features (uids, names, types, suppression, status), the
# parameters, the bodies (uids, names, volumes within 1e-6 relative) and
# every body's face names. A design that cannot be replayed by itself (the
# export leaves imported bodies out or refuses the design in words, or the
# script needs a file or an option its own test gives it) is skipped with
# exit status 5, and the output says why.
# A script's simulation studies are not solved for it: the design is built
# without the solves, the use of their results and the expectations, which
# the script's own test checks (script_export::unsolved_script). Only a
# script that makes a feature of a result is run whole.
# A new script that only its test's own opened design can run (`run --open`,
# a reported design) goes into tests/opened-design/ instead: the glob below
# takes no subfolder, so no round trip that could only be skipped is
# registered for it (mitcad#6052).
#
# Included from tools/cli/CMakeLists.txt inside its BUILD_TESTING block.

# The command itself: a file written and replayed, the script printed,
# --upto, usage errors.
add_test(NAME cli.export_script
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPT=${CMAKE_CURRENT_SOURCE_DIR}/tests/block_fillet_chamfer.json" "-DUPTO=Fillet1"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/export-script" -P "${CMAKE_CURRENT_SOURCE_DIR}/export-script-test.cmake")
set_tests_properties(cli.export_script PROPERTIES TIMEOUT 300)

# One time limit for the whole family, 400 s times MITCAD_TEST_TIME_SCALE, with
# no exceptions: no round trip that passes takes that long (the slowest pass
# of a week of checks took 338 s), so one that runs into it has become slower
# or hangs. A script whose round trip needs more gets a smaller design, not a
# higher limit.
file(GLOB round_trip_scripts CONFIGURE_DEPENDS "${CMAKE_CURRENT_SOURCE_DIR}/tests/*.json")
foreach(path IN LISTS round_trip_scripts)
  get_filename_component(script "${path}" NAME_WE)
  add_test(NAME cli.script_round_trip.${script} COMMAND mitcad-cli export-script "${path}" --check)
  set_tests_properties(cli.script_round_trip.${script} PROPERTIES
    SKIP_RETURN_CODE 5 TIMEOUT 400 LABELS script_round_trip RESOURCE_LOCK cli_script_${script})
endforeach()

# A round trip runs its script's commands, file exports too, in the same
# folder as the script's own test cli.<script> (this build folder): run
# beside each other, one read back the file the other was writing under
# the same name (cli.sheet_flange_corner's DXF read with no entities,
# mitcad#2930). The script's lock keeps the two apart; it is added at the
# end of the folder, when every cli.<script> test exists.
function(mitcad_script_round_trip_locks)
  foreach(path IN LISTS round_trip_scripts)
    get_filename_component(script "${path}" NAME_WE)
    if(TEST cli.${script})
      set_property(TEST cli.${script} APPEND PROPERTY RESOURCE_LOCK cli_script_${script})
    endif()
  endforeach()
endfunction()
cmake_language(DEFER CALL mitcad_script_round_trip_locks)
