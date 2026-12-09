# SPDX-License-Identifier: MIT
# The Hole panel's user presets (mitcad#3865): the fields kept, physical
# values with their units, applying in a design in inches without touching
# the placement or the bodies, the store's save, rename and delete read back
# through another settings object, the names refused, and the User Preset
# row's labels under a translator (mitcad#3934). Qt Core and the
# command state (framework/LengthUnits.cpp is in test_app by hole_sizes).
target_sources(test_app PRIVATE tests/hole_presets.cpp commands/HolePresets.cpp commands/HolePresets.hpp)
