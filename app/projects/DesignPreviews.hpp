// SPDX-License-Identifier: MIT
#pragma once

// The designs' saved previews in the Projects panel's rows (mitcad#7411,
// app/command-notes/projects-panel-previews.md): Show Previews draws, in a
// design row's icon slot, the picture a save writes from the 3D view
// (recent::designPreviewPath, as the Start page's cards show it), and the
// preset's icon centered in the same slot for a design without one.
//
// DesignPreviews finds and reads the pictures on a thread of its own and
// keeps each by its design's path and its file's time and size: a look at a
// picture that has not changed reads no file again. designRowIcon is the
// slot's icon. Plain Qt Core and Gui, for app.unit. UI thread only.

#include <atomic>
#include <functional>

#include <QHash>
#include <QIcon>
#include <QImage>
#include <QObject>
#include <QSet>
#include <QSize>
#include <QString>
#include <QStringList>
#include <QThreadPool>
#include <QVector>

namespace mitcad {

class DesignPreviews : public QObject {
public:
  // Told the designs whose picture came, changed or went, and those found
  // to have none for the first time.
  using Changed = std::function<void(const QStringList& designs)>;

  explicit DesignPreviews(Changed changed, QObject* parent = nullptr);
  // Waits for the file being read, at most.
  ~DesignPreviews() override;

  // The designs whose pictures are kept (absolute paths), each no larger
  // than `pixels`; the others' are dropped. Looks for all of them.
  void setDesigns(const QStringList& designs, const QSize& pixels);
  // Looks again for a design's picture (a save wrote it); nothing for a
  // design that is not kept.
  void look(const QString& design);

  // Whether a design's picture has been looked for, and the picture: null
  // when there is none (or it is not known yet).
  bool known(const QString& design) const { return m_held.contains(design); }
  QImage picture(const QString& design) const { return m_held.value(design).picture; }

private:
  // A picture as read, with its file's time (ms) and size; -1 without a
  // file.
  struct Held {
    qint64 time = -1;
    qint64 size = -1;
    QImage picture;
  };
  struct Request {
    QString design;
    QString preview;
    bool known = false;
    qint64 time = -1;
    qint64 size = -1;
  };
  struct Found {
    QString design;
    Held held;
  };

  void start();
  void take(const QVector<Found>& found, const QSize& pixels);

  Changed m_changed;
  QSize m_pixels;
  QSet<QString> m_designs;
  QHash<QString, Held> m_held;
  QStringList m_waiting; // looked for by the next read
  bool m_running = false;
  std::atomic_bool m_stop{false};
  QThreadPool m_pool; // one thread
};

// A design row's icon for a slot of `slot` logical pixels: the picture as
// large as fits, or without one `preset` in its own size (`iconSide`),
// centered. The icon draws itself in the same proportions at any size.
QIcon designRowIcon(const QImage& picture, const QIcon& preset, const QSize& slot, int iconSide);

} // namespace mitcad
