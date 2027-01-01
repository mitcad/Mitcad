// SPDX-License-Identifier: MIT
#pragma once

// The Projects panel's folded folders (mitcad#2619, GitHub
// mitcad/Mitcad#691): which folders of which project the user left closed,
// kept on this computer (the setting projects/foldedFolders, a JSON object
// of project folder -> folder paths) so that they are closed again after
// the panel reads its projects and after a restart. A folder is open unless
// it is listed, so a fresh settings profile shows every folder open, as
// before. A project is known by its folder (cleaned, with '/' separators;
// the letter case ignored on Windows), a folder by its path relative to it
// ("frame/rails"). Only the view: nothing of a project changes. The setting
// stays on this computer (it names its folders; SettingsTransfer does not
// carry it).

#include <QHash>
#include <QSet>
#include <QString>
#include <QStringList>

class QSettings;

namespace mitcad {

class ProjectFolds {
public:
  // The setting's key.
  static QString settingKey();
  // From the application's settings, or the ones given.
  static ProjectFolds load();
  static ProjectFolds load(const QSettings& settings);
  // Into them; an empty set removes the setting.
  void save() const;
  void save(QSettings& settings) const;

  // Whether a folder of the project at `root` is folded.
  bool isFolded(const QString& root, const QString& folder) const;
  // A folder closed (`folded`) or opened, by hand; true when that changed
  // what is kept.
  bool setFolded(const QString& root, const QString& folder, bool folded);
  // Collapse All (mitcad#2619): `folder` (relative; "" the project's top,
  // which is no folder and stays as it is) and every one of `folders` (the
  // project's folders) at or below it folded; the others keep their state.
  // True when that changed what is kept.
  bool foldBranch(const QString& root, const QString& folder, const QStringList& folders);
  // A folder renamed or moved by MitCad (relative paths): its fold and those
  // of the folders in it go along. True when that changed what is kept.
  bool moveBranch(const QString& root, const QString& from, const QString& to);
  // The project's folders as read (`folders`): folds of folders that are no
  // longer there (deleted, or renamed or moved outside MitCad) are dropped, so that a folder
  // made again by that name starts open. True when that changed what is
  // kept.
  bool keepOnly(const QString& root, const QStringList& folders);
  // The folded folders of a project, sorted.
  QStringList folded(const QString& root) const;
  bool isEmpty() const { return m_folded.isEmpty(); }

  // Whether `path` is `folder` or inside it ("" holds every path).
  static bool inBranch(const QString& path, const QString& folder);
  // The key a project is kept by.
  static QString projectKey(const QString& root);
  // A folder's path as kept: '/' separators, none at the ends.
  static QString folderKey(const QString& folder);

  // The setting's text (a JSON object, its keys and lists sorted), and the
  // set read from it (anything that is not such an object: none).
  QString toText() const;
  static ProjectFolds fromText(const QString& text);

private:
  QHash<QString, QSet<QString>> m_folded; // by projectKey
};

} // namespace mitcad
