# SPDX-License-Identifier: MIT
# A test flight's and a flight mode's picture (mitcad#6077): the ground under
# an aircraft that stays in the design, the cameras, the keys, a flight
# mode's motion and the readouts: plain Qt Core (the flow studies' shared
# logic comes with flow_study.cmake).
target_sources(test_app PRIVATE tests/flight_math.cpp simulate/FlightMath.cpp)
