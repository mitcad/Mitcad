# SPDX-License-Identifier: MIT
# The library looks' textures on the internet (mitcad#4092): asked once,
# fetched by a fake source, kept in the cache with its note, embedded; a
# second design from the cache; a no; a test run. TextureSource and
# TextureUse come with texture_sources.
target_sources(test_app PRIVATE tests/library_textures.cpp
               materials/LibraryTextures.cpp materials/LibraryTextures.hpp)
