// SPDX-License-Identifier: MIT
#pragma once

// The tiles' pictures of the part grid (PartPicker.hpp), read and decoded in
// batches outside the UI thread (mitcad#7269). The pictures of one library
// version are asked with one `library_preview`, so that the repository is
// opened once for all of them.

#include <functional>

#include <QImage>
#include <QJsonObject>
#include <QList>
#include <QString>

namespace mitcad {

// A picture to read: a kept file's, else a library component's.
struct TilePicture {
  QString key;   // the caller's
  QString label; // for the log
  QString file;
  QString library;
  QString url;
  QString rev; // empty: the newest version
  QString component;
  QString config; // a row with a picture of its own, else empty
};

// A picture as it is on a tile (pictureOnTile); null when there is none.
struct TilePictureRead {
  QString key;
  QImage image;
  QString line; // what the log says of it
  bool fromFile = false;
};

// Reads them, in the order given. `run` runs a library command (Libraries.hpp,
// libraryCommand). Touches no widget: for a thread of the pool.
QList<TilePictureRead> readTilePictures(const QList<TilePicture>& wanted,
                                        const std::function<QJsonObject(const QJsonObject& command)>& run);

} // namespace mitcad
