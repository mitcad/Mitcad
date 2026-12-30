# SPDX-License-Identifier: MIT
# Contour Flange measured by Tangent Length (mitcad#7307, GitHub
# mitcad/Mitcad#1996), with the real kernel. A sheet of its own: the chain
# (0,0)-(40,0)-(40,30)-(70,30), t = 2, r = 3, comes out 40, 30 and 30
# straight and keeps that through a thickness and a radius edit; one line
# of another reading beside the rest; an arc's lines unchanged; refusals
# that name the line and its length (tests/sheet_contour_tangent.json). On
# an edge: a two-line section with no Position and with each one, a line of
# its own reading, two edges, a thickness edit and refusals that leave the
# plate as it was (tests/sheet_contour_flange_tangent.json). Analytic
# volumes, boxes and Flat Patterns. That a saved definition is read back is
# core.model.sheet's.
foreach(tangent_case sheet_contour_tangent sheet_contour_flange_tangent)
  add_test(NAME cli.${tangent_case}
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/${tangent_case}.json")
endforeach()
