// SPDX-License-Identifier: MIT
// A process ends while the task of a texture folder's first thumbnail is still
// starting (materials/FolderTextureSource.cpp, mitcad#7977). That it ends is
// the check, by the test's time limit: on Windows a pool destroyed among the
// exit functions could wait forever for a thread that was starting.
#include "materials/FolderTextureSource.hpp"

#include <QImage>
#include <QString>
#include <QStringList>

#include "bundled_test.hpp"

MITCAD_BUNDLED_TEST(folder_thumbnail_at_exit) {
  mitcad::FolderTextureSource source{QStringList()};
  mitcad::TextureAsset asset;
  asset.id = QStringLiteral("at_exit");
  // No such file: the task starts as any other and leaves nothing in the cache.
  asset.thumbnail = QStringLiteral("no-such-folder/at_exit_diff.png");
  source.thumbnail(asset, 48, nullptr, [](const QImage&) {});
  return 0;
}
