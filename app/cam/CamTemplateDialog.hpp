// SPDX-License-Identifier: MIT
#pragma once

// Insert Template… (idea C1, docs/cam.md "Templates"): the user's CAM
// templates, and for the one chosen what inserting it does, as the
// cam_template_plan query says: per template tool the machine's same tool,
// else a choice (make the template's tool as it is, the default; use one of
// the machine's tools, its differences and warnings shown; leave its
// operations out), and per operation what it picks on this part. Accepted,
// templateId() and answers() are what cam_template_insert takes.

#include <functional>

#include <QDialog>
#include <QJsonArray>
#include <QJsonObject>

class QComboBox;
class QLabel;
class QPushButton;
class QTableWidget;

namespace mitcad {

class CamTemplateDialog : public QDialog {
  Q_OBJECT

public:
  struct Host {
    // A model query; throws std::exception when refused.
    std::function<QJsonObject(const QJsonObject&)> query;
    // A model command (cam_template_delete); false when refused (said).
    std::function<bool(const QJsonObject&)> command;
  };

  // `setup`: the setup the operations go into (operation templates), or 0
  // for a whole setup's template made a new setup.
  CamTemplateDialog(Host host, int setup, QWidget* parent = nullptr);

  QString templateId() const { return m_id; }
  QString templateName() const;
  // cam_template_insert's `tools`: one answer per template tool the
  // machine has not got the same of.
  QJsonArray answers() const;

private:
  void list();
  void plan();
  void fillTools();
  void fillOperations();
  void deleteTemplate();

  Host m_host;
  int m_setup;
  QString m_id;
  QJsonArray m_templates;
  // The library's template files that could not be read, told under every plan.
  QString m_problems;
  QJsonObject m_plan;
  QComboBox* m_choose = nullptr;
  QLabel* m_about = nullptr;
  QTableWidget* m_tools = nullptr;
  QTableWidget* m_operations = nullptr;
  QLabel* m_summary = nullptr;
  void addSummary(const QString& text);
  QPushButton* m_insert = nullptr;
  QPushButton* m_delete = nullptr;
  bool m_filling = false;
};

} // namespace mitcad
