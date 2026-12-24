// SPDX-License-Identifier: MIT
#pragma once

// Project Settings' Project instructions section (mitcad#5776): Markdown
// guidance for AI assistants that applies to every design of the project
// (modeling conventions, manufacturing rules, working practices), a shared
// setting recorded as a version when it changes. The section shows the
// text's first lines and what assistants get of it; Edit… opens the editor
// (agent/AgentContentDialogs.hpp), whose Share with AI assistants approves
// the saved text on this computer; Clear removes it.

#include <functional>

#include <QGroupBox>
#include <QJsonObject>
#include <QString>

class QLabel;
class QPushButton;

namespace mitcad {

class ProjectInstructionsSection : public QGroupBox {
public:
  struct Host {
    // Who records the version ("" when nobody: the change is refused).
    std::function<QString()> author;
    // A change refused, in words ("" clears it).
    std::function<void(const QString&)> problem;
    // A change written: the version's commit ("" when none was recorded).
    std::function<void(const QString&)> written;
  };

  ProjectInstructionsSection(QString root, Host host, QWidget* parent = nullptr);

  // The section as the project's shared settings have it.
  void read(const QJsonObject& shared);

private:
  void edit();
  // Writes `text` (empty clears); `share`: approved for AI assistants as
  // saved.
  void write(const QString& text, bool share);

  QString m_root;
  Host m_host;
  QString m_text;
  QLabel* m_summary = nullptr;
  QLabel* m_status = nullptr;
  QPushButton* m_edit = nullptr;
};

} // namespace mitcad
