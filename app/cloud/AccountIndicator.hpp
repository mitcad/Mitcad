// SPDX-License-Identifier: MIT
#pragma once

// The account indicator (mitcad#2628): the MitCad Cloud account in the
// status bar beside the project indicator (the Docked layout of macOS), in
// the top bar's row beside it elsewhere (both layouts; the Floating row as
// a flat icon button with a caret). It says whether MitCad Cloud is on and
// who is signed in, and its menu holds what left the File menu: Sign In…,
// Sign Out, Turn on MitCad Cloud… (as cloudCommandOffered offers them) and
// Preferences › MitCad Cloud.

#include <functional>
#include <utility>
#include <vector>

#include <QString>
#include <QToolButton>

class QMenu;

namespace mitcad {

class AccountIndicator : public QToolButton {
  Q_OBJECT
  // The top bar's row (TitleBar sets it, as for the project indicator).
  Q_PROPERTY(bool compact READ isCompact WRITE setCompact)

public:
  struct State {
    bool on = false;       // MitCad Cloud is on (mitcad#2322)
    bool signedIn = false; // an account (not only the app's own identity)
    QString account;       // its name
    bool operator==(const State& other) const {
      return on == other.on && signedIn == other.signedIn && account == other.account;
    }
    bool operator!=(const State& other) const { return !(*this == other); }
  };

  // `trigger` runs a command of the registry by its id (cloud.sign_in, ...).
  explicit AccountIndicator(std::function<void(const QString& id)> trigger, QWidget* parent = nullptr);

  void setState(const State& state);
  const State& state() const { return m_state; }

  // The words shown: the account's name, "Not signed in", "MitCad Cloud
  // off"; and logged: "on, signed in as Ada", "on, not signed in", "off".
  static QString shownText(const State& state);
  static QString loggedText(const State& state);
  // The menu's entries for a state: each command's id and its text, in
  // order.
  static std::vector<std::pair<QString, QString>> entries(const State& state);

  QSize sizeHint() const override;
  bool isCompact() const { return m_compact; }
  void setCompact(bool compact);
  // Never shown while MitCad Cloud is not available (mitcad#2988,
  // cloudAvailable()), wherever the window puts it.
  void setVisible(bool visible) override;

protected:
  void paintEvent(QPaintEvent* event) override;
  void moveEvent(QMoveEvent* event) override;
  void resizeEvent(QResizeEvent* event) override;

private:
  void refresh();
  void fillMenu();
  void logPlace();

  std::function<void(const QString& id)> m_trigger;
  State m_state;
  bool m_told = false; // the state logged once at least
  QMenu* m_menu = nullptr;
  bool m_compact = false;
  bool m_placePending = false;
  QString m_loggedPlace;
};

} // namespace mitcad
