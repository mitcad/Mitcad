# SPDX-License-Identifier: MIT
# The wings of the design an Aircraft study's surfaces are linked to
# (mitcad#7785, simulate/AircraftLink.hpp): what the panels offer and the link
# as the study keeps it. Plain Qt Core; the header has all of it.
target_sources(test_app PRIVATE tests/aircraft_link.cpp)
