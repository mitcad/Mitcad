# SPDX-License-Identifier: MIT
# Shaft grooves (mitcad#6397) on the real kernel: the volumes and diameters
# of the ring grooves of DIN 471, DIN 472 and DIN 6799, keyways with round
# and square ends, a hub's keyway over its shaft's with a key in both that
# clashes with neither, an ASME B17.1 keyway's depth, and a shaft without a
# ring refused in words (tests/shaft_grooves.json).
add_test(NAME cli.shaft_grooves COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shaft_grooves.json")
