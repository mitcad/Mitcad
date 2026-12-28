# SPDX-License-Identifier: MIT
# CAM's Stock Material from the design's and the libraries' materials
# (mitcad#7215), with slicer_material_rows.cmake's print/SlicerMaterialRows.cpp:
# plain Qt Core.
target_sources(test_app PRIVATE tests/cam_stock_materials.cpp cam/CamStockMaterials.cpp cam/CamStockMaterials.hpp
               cam/CuttingGroups.cpp cam/CuttingGroups.hpp)
