# SPDX-License-Identifier: MIT
# A cosmetic tapped hole in a flange with the Flat Pattern shown and hidden
# (mitcad#5757): while the body is shown flat, the threads query gives the
# thread's axis on the Flat Pattern's developed solid (`flat`), at the hole
# in the flat sheet, with the base or the flange fixed; not shown or hidden
# again, no `flat`, the thread on the folded wall as before.
add_test(NAME cli.sheet_flat_cosmetic_thread_5757
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_flat_cosmetic_thread_5757.json")
