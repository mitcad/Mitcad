# SPDX-License-Identifier: MIT
# The time one timeline item gets (mitcad#7056): the seconds of --item-time
# reach the items: an extrusion the replay builds in the time it has
# (cli.import_f3d_last_item, the same file, written by
# cli.f3d_deviation_files) takes the file's bodies when it gets a
# microsecond. (What an item does with it: the test
# the_item_time_given_is_an_item_s_whole_time of core/import-replay.)
if(TEST cli.f3d_deviation_files)
  add_test(NAME cli.import_f3d_item_time_over
    COMMAND mitcad-cli import-f3d "${exchange}/deviation/Rounding.f3d" --dump "${exchange}/deviation/Rounding.dump.json"
            --item-time 0.000001)
  set_tests_properties(cli.import_f3d_item_time_over PROPERTIES FIXTURES_REQUIRED cli_f3d_deviation
    PASS_REGULAR_EXPRESSION "Extrude1 +ExtrudeFeature +fallback"
    FAIL_REGULAR_EXPRESSION "Extrude1 +ExtrudeFeature +parametric")
endif()
