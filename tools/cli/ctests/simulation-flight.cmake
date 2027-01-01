# SPDX-License-Identifier: MIT
# Test flights (mitcad#6077): a glider modelled on the real kernel balances
# and glides as its aerodynamics study says, stalls when pulled up and ends
# at the ground; a study without air forces refuses a flight, the aircraft's
# motions and flight settings in words (tests/simulation_flight.json).
add_test(NAME cli.simulation_flight
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_flight.json")
# Without a start speed (mitcad#8089): a glider whose fin stands on the
# tailplane balances hands off as with the fin a little higher
# (tests/simulation_flight_hands_off.json).
add_test(NAME cli.simulation_flight_hands_off
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_flight_hands_off.json")
