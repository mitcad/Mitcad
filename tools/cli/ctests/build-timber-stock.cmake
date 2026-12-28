# SPDX-License-Identifier: MIT
# A timber offcut after the cut that separates it (mitcad#7302, GitHub
# #2028): build_cut_list on the reported 48 x 98 member of 1200 mm at a kerf
# of 6 and 3 mm, from the standard stock lengths and from 5400 mm alone,
# beside a profile that is counted as before. On the synthetic timber and
# profile of build_timber_stock.mitcad.
add_test(NAME cli.build_timber_stock
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/build_timber_stock.json"
          --open "${CMAKE_CURRENT_SOURCE_DIR}/tests/build_timber_stock.mitcad")
