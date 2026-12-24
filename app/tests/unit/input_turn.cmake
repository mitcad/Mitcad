# SPDX-License-Identifier: MIT
# Input and queued calls while a job holds the model (mitcad#6114): their
# order, each once, against a stand-in of the window: plain Qt Widgets.
target_sources(test_app PRIVATE tests/input_turn.cpp framework/InputTurn.hpp framework/ModelBusy.hpp)
