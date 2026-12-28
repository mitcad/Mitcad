# SPDX-License-Identifier: MIT
# Silhouette Curve with the real kernel (mitcad#7003, GitHub
# mitcad/Mitcad#1955). cli.silhouette_curve_7003: along Z on a lying
# cylinder and cone (their lines) and a torus (two loops), at 0 and 3
# degrees of draft, and Split Face at them. cli.silhouette_curve_parting_7003:
# a barrel's silhouette as a pipe's path and, through Split Face, as the
# parting line of a Draft, all following an edit of its profile.
# cli.silhouette_curve_freeform_7198: the same chain on a loft through three
# ellipses, whose silhouette is no circle and lies in no plane (mitcad#7198).
foreach(silhouette IN ITEMS silhouette_curve_7003 silhouette_curve_parting_7003 silhouette_curve_freeform_7198)
  add_test(NAME cli.${silhouette}
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/${silhouette}.json")
endforeach()
# The Draft's region writes its steps to the log: the first one that lost
# the body shows there when the test fails.
set_tests_properties(cli.silhouette_curve_parting_7003 cli.silhouette_curve_freeform_7198 PROPERTIES ENVIRONMENT "MITCAD_SHELL_TRACE=1")
