// SPDX-License-Identifier: MIT
#pragma once

// Export on Save's files written in the background (mitcad#7241,
// app/command-notes/export-on-save.md). After a save the window hands over
// its idle document; the files are written from a copy of it as it was
// saved (the bridge's ExportRun) on a thread of the writer's own, while the
// design is edited, computed and drawn. A save made meanwhile waits: the
// run under way ends, then the newest saved state is written once.
//
// On the window's thread, except the run itself. Read by the test
// app.export_on_save_writer.

#include <functional>
#include <memory>

#include <QJsonObject>
#include <QObject>
#include <QString>

#include "mitcad_bridge/lib.h"

namespace mitcad {

class ModelWorker;

class ExportOnSaveWriter : public QObject {
  Q_OBJECT

public:
  // The files written last for a design, by format, as this computer knows
  // them (export_on_save::writtenFiles). Asked for a save that waited, once
  // `finished` told of the run before it.
  using Written = std::function<QJsonObject(const QString& design)>;

  explicit ExportOnSaveWriter(Written written, QObject* parent = nullptr);
  // Stops a run and waits for its thread; letGo does not wait.
  ~ExportOnSaveWriter() override;

  // The files of the design just saved at `design`: `request` as
  // `write_export_on_save` takes it, without `design` and `written`.
  // Nothing runs when every file is as it was. Throws what the model says
  // when it cannot be prepared.
  void write(const Document& document, const QString& design, QJsonObject request);

  // Files are being written, or a save waits for its turn.
  bool running() const { return m_running != nullptr || m_waiting != nullptr; }
  // Gives up what runs and waits: the older files stay. `finished` follows
  // for the one that ran.
  void stop();
  // The files the last run left alone because MitCad did not write them are
  // written over, from the state that was saved then. False when that state
  // is gone (another save came).
  bool replaceForeign(const QString& design);
  // The window goes: what runs is stopped and the writer deletes itself
  // when its thread is done, so that nobody waits for it. No signal follows.
  void letGo();

  // For the tests: called on the writer's thread before the files are
  // written.
  void setBeforeRun(std::function<void()> before) { m_beforeRun = std::move(before); }

signals:
  // What became of the files: `write_export_on_save`'s answer. Not for a
  // save that changed nothing.
  void finished(const QString& design, const QJsonObject& answer);

private:
  struct Files;

  void start(std::unique_ptr<Files> files);
  void runEnded();

  Written m_written;
  std::function<void()> m_beforeRun;
  std::unique_ptr<Files> m_running;
  std::unique_ptr<Files> m_waiting;
  std::unique_ptr<Files> m_offered; // ended with foreign files
  ModelWorker* m_worker = nullptr;
  bool m_letGo = false;
};

} // namespace mitcad
