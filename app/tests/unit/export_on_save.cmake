# SPDX-License-Identifier: MIT
# Export on Save (mitcad#7241): this computer's record of a design's files
# and folder, where a chosen folder is kept, the words of what became of the
# files, and the window that sets it.
target_sources(test_app PRIVATE tests/export_on_save.cpp
               files/ExportOnSave.cpp files/ExportOnSave.hpp files/ExportOnSaveText.hpp
               files/ExportOnSaveDialog.cpp files/ExportOnSaveDialog.hpp
               framework/DesignTags.cpp framework/DesignTags.hpp
               framework/ModelMessages.cpp framework/ModelMessages.hpp framework/ModelMessageTemplates.cpp)
