# SPDX-License-Identifier: MIT
# ambientCG as the source of the library looks' textures (mitcad#4092): the
# zip's maps by their names, the cache, the errors; a fake fetcher and zip
# reader (no network, no bridge). TextureFetcher, TextureSource and
# TextureUse come with polyhaven_source and texture_sources.
target_sources(test_app PRIVATE tests/ambientcg_source.cpp
               materials/AmbientCgTextureSource.cpp materials/AmbientCgTextureSource.hpp)
