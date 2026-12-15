# SPDX-License-Identifier: MIT
# Knurls (mitcad#4614) on the real kernel: a straight knurl over a shaft's
# whole side and over a band of it, with the volumes of their developed
# profiles; crossed knurls with raised and sunken points; a pitch too
# coarse for the face refused in words.
add_test(NAME cli.knurls COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/knurls.json")
set_tests_properties(cli.knurls PROPERTIES TIMEOUT 600)
