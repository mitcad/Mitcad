// SPDX-License-Identifier: MIT
#pragma once

// Project Settings' Design policy section (mitcad#4973): the project's
// design policy, a shared setting recorded as a version when it changes.
// Default preset (None, a built-in preset or an own one); Enforce, which
// keeps the roots of the project's designs within the allowed presets
// (check boxes, the default one of them); and the report of the designs
// that do not match an enforced policy, which stay as they are until their
// users bring them to an allowed preset.

#include <functional>

#include <QGroupBox>
#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QString>

class QCheckBox;
class QComboBox;
class QLabel;
class QVBoxLayout;

namespace mitcad {

class ProjectDesignPolicySection : public QGroupBox {
public:
  struct Host {
    // Who records the version ("" when nobody: the change is refused).
    std::function<QString()> author;
    // A change refused, in words ("" clears it).
    std::function<void(const QString&)> problem;
    // A change written: the version's commit ("" when none was recorded).
    std::function<void(const QString&)> written;
  };

  ProjectDesignPolicySection(QString root, Host host, QWidget* parent = nullptr);

  // The section as the project's shared settings have it, and the report
  // read again.
  void read(const QJsonObject& shared);

private:
  // A control changed: the policy written once its signal is done.
  void changed();
  void write();
  void readReport();
  void showAllowed();
  // Every preset offered: the built-in ones, the user's own and the
  // project's stored ones (each id once).
  QStringList presetIds() const;
  QString label(const QString& id) const;

  QString m_root;
  Host m_host;
  bool m_reading = false;
  QJsonArray m_projectPresets; // the own presets the project stores
  QComboBox* m_default = nullptr;
  QCheckBox* m_enforced = nullptr;
  QWidget* m_allowedBox = nullptr;
  QVBoxLayout* m_allowedLayout = nullptr;
  QList<QCheckBox*> m_allowed;
  QLabel* m_report = nullptr;
};

} // namespace mitcad
