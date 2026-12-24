# SPDX-License-Identifier: MIT
# Project body references as construction (mitcad#5897, GitHub
# mitcad/Mitcad#1834): off by default, saving, a store that changes
# nothing, independence of Project's Geometry Type, Restore Defaults and the
# settings transfer; plain Qt Core.
target_sources(test_app PRIVATE tests/sketch_body_reference_construction.cpp sketch/BodyReferenceConstruction.cpp
               sketch/BodyReferenceConstruction.hpp framework/SettingsTransfer.cpp framework/SettingsTransfer.hpp)
