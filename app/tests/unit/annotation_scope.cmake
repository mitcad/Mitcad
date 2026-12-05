# SPDX-License-Identifier: MIT
# Annotations scoped to the model view (mitcad#3248): the shown bodies and
# the feature being edited decide which entries of the annotations query
# are drawn; plain Qt Core.
target_sources(test_app PRIVATE tests/annotation_scope.cpp view/MeasurementDrawing.cpp view/MeasurementDrawing.hpp)
