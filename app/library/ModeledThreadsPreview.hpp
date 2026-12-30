// SPDX-License-Identifier: MIT
#pragma once

// A library component with Modeled Threads as placing it makes it, before it
// is placed (mitcad#7715; app/command-notes/library-modeled-threads.md): its
// bodies with the grooves, and what the model says of the threads that stay
// cosmetic in the size chosen. Cutting the grooves takes from a tenth of a
// second to seconds, so it is read in the background
// (DocumentSession::readAsync), meshed for the view there, and kept for each
// size: the preview then only moves it as the pointer and the pick do. The
// read gives way to any use of the model and is asked again, so a size
// chosen or a click never waits for it.
//
// Logged: "Modeled threads preview of <component> <row>: made, 1 threads stay
// cosmetic", "…: refused: <why>".

#include <memory>
#include <vector>

#include <QByteArray>
#include <QJsonArray>
#include <QJsonObject>
#include <QObject>
#include <QPointer>
#include <QString>
#include <QTimer>

#include <TopoDS_Shape.hxx>
#include <gp_Trsf.hxx>

namespace mitcad {

class DocumentSession;

class ModeledThreadsPreview : public QObject {
  Q_OBJECT

public:
  // What a size makes.
  struct Made {
    QByteArray key;
    // The bodies, where the placement they were asked with puts them (`at`,
    // in the design); null when they were not asked for or could not be made.
    TopoDS_Shape shape;
    gp_Trsf at;
    QJsonArray looks; // `mount_preview`'s, of these bodies
    // The answer's `cosmetic_threads` and `cosmetic_threads_message`
    // (keptThreadsText).
    QJsonObject kept;
    QString error; // why the model could not say, in its words
  };

  explicit ModeledThreadsPreview(DocumentSession& session, QObject* parent = nullptr);

  // The size `key`, null while it is not made.
  std::shared_ptr<const Made> made(const QByteArray& key) const;
  // Asks for it with `fields` (`mount_preview`'s, the placement at `at`),
  // instead of another one asked for before; `landed` tells when it is
  // there. With `bodies` false only for what stays cosmetic.
  void ask(const QByteArray& key, const QJsonObject& fields, const gp_Trsf& at = gp_Trsf(), bool bodies = true);
  // Nothing is asked for any more.
  void stop();

signals:
  // The size asked for last is there.
  void landed();

private:
  void start();
  void keep(std::shared_ptr<const Made> size);

  struct Wanted {
    QByteArray key;
    QJsonObject fields;
    gp_Trsf at;
    bool bodies = true;
  };

  QPointer<DocumentSession> m_session;
  QTimer m_timer;
  Wanted m_wanted;       // an empty key: nothing
  QByteArray m_asking;   // the size the job that runs reads
  std::vector<std::shared_ptr<const Made>> m_made; // the newest last
};

} // namespace mitcad
