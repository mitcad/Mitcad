// SPDX-License-Identifier: MIT
#pragma once

// Automatic updates (mitcad#9): the notice under the toolbar. It never
// blocks the window: an offer (Release Notes, Install, Skip This Version,
// Later), a download's progress (Cancel) or a message (Close; Try Again
// after an update that was not installed, mitcad#1454). Each state
// is logged ("Update notice: ..."), the UI tests read it.
//
// The same notice also sits on the Updates page of Tools › Preferences
// (mitcad#3838, Placement::Page): its text over its buttons, so that it
// fits the page, and logged as "Update notice in Preferences (<state>):
// ...", so that the bars' lines stay as they were.

#include <QList>
#include <QString>
#include <QWidget>

#include "TrialOffer.hpp"
#include "framework/NoticeLevel.hpp"

class QHBoxLayout;
class QLabel;
class QProgressBar;
class QPushButton;

namespace mitcad {

class UpdateNotice : public QWidget {
  Q_OBJECT

public:
  // Where the notice is: a window's bar under the toolbar (one row), or the
  // Updates page of Preferences (the text over the buttons).
  enum class Placement { Bar, Page };

  explicit UpdateNotice(QWidget* parent = nullptr, Placement placement = Placement::Bar);

  // A newer release; `installable`: Install, else the release page only;
  // `skippable`: Skip This Version (not for a release without a download
  // for this platform, mitcad#1390). `html` is rich text: the caller
  // escapes every value in it (toHtmlEscaped), as values come from the
  // network (mitcad#938).
  // `actions`: more buttons, before the notice's own (a trial version's
  // Open Release Page, mitcad#5973); `notes`: Release Notes.
  void showOffer(const QString& html, bool installable, bool skippable, const QList<UpdateAction>& actions = {},
                 bool notes = true);
  // A download or check under way; total 0: no percentage. Plain text.
  void showProgress(const QString& plain, qint64 received, qint64 total);
  // Plain text, shown as it is: an error may carry a server's text. Its
  // level gives its icon (mitcad#1040): an error's, a success's check (up
  // to date after Check for Updates), the update icon for information.
  // `retry`: Try Again beside Close (an update that was not installed,
  // mitcad#1454). `actions`: buttons before Close (a trial version's Sign
  // In…, mitcad#5973).
  void showMessage(const QString& plain, NoticeLevel level = NoticeLevel::Information, bool retry = false,
                   const QList<UpdateAction>& actions = {});
  // The notice's text as shown, without markup.
  QString text() const;

signals:
  void releaseNotesClicked();
  void installClicked();
  void skipClicked();
  void laterClicked();
  void cancelClicked();
  void retryClicked();
  // A button of `actions`, by its id.
  void actionClicked(const QString& id);
  // Close and Later both hide the notice (closed() follows each).
  void closed();

private:
  void present(const QString& state, const QString& html);
  // The buttons of `actions` in the place of the earlier ones.
  void setActions(const QList<UpdateAction>& actions);
  // Every button in the order they stand.
  QList<QPushButton*> buttons() const;

  // "Update notice" in a bar, "Update notice in Preferences" on the page.
  QString m_logName;
  QLabel* m_icon = nullptr; // the update icon, or the message's level's (mitcad#1040)
  QLabel* m_text = nullptr;
  QProgressBar* m_progress = nullptr;
  QPushButton* m_notes = nullptr;
  QPushButton* m_install = nullptr;
  QPushButton* m_skip = nullptr;
  QPushButton* m_later = nullptr;
  QPushButton* m_cancel = nullptr;
  QPushButton* m_retry = nullptr;
  QPushButton* m_close = nullptr;
  // The row the buttons stand in, and the buttons of the actions shown.
  QHBoxLayout* m_buttonRow = nullptr;
  QList<UpdateAction> m_actions;
  QList<QPushButton*> m_actionButtons;
};

} // namespace mitcad
