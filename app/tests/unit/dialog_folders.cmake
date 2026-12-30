# SPDX-License-Identifier: MIT
# The file dialogs' folders per group (mitcad#498) and the folder a design was
# first saved in (mitcad#7912), by the design's key of framework/DesignTags.
target_sources(test_app PRIVATE tests/dialog_folders.cpp framework/DialogFolders.cpp framework/DialogFolders.hpp
               framework/InitialFolder.cpp framework/InitialFolder.hpp
               framework/DesignTags.cpp framework/DesignTags.hpp)
