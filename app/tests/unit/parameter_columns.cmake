# SPDX-License-Identifier: MIT
# Edit Parameters' columns (mitcad#5572, mitcad#5632): the Comment header
# whole and Comment wider than each numeric column at the dialog's default
# width, Name, Expression and Value as wide as their longest text, every
# header's room in a narrower window, a cut label with "…"; plain Qt
# Widgets.
target_sources(test_app PRIVATE tests/parameter_columns.cpp browser/ParameterColumns.cpp
               browser/ParameterColumns.hpp browser/DecimalAlign.cpp browser/DecimalAlign.hpp)
