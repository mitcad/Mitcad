// SPDX-License-Identifier: MIT
#include "ComponentVotes.hpp"

#include <QHBoxLayout>
#include <QLabel>
#include <QMessageBox>
#include <QPointer>
#include <QPushButton>
#include <QToolButton>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/Dialogs.hpp"
#include "../framework/Icons.hpp"
#include "../mcp/LogNames.hpp"
#include "CloudCommunity.hpp"
#include "ComponentReportDialog.hpp"

namespace mitcad {
namespace {

QString keyOf(const QString& library, const QString& component) {
  return QStringLiteral("%1/%2").arg(library, component);
}

QToolButton* voteButton(const QString& name, const QString& icon) {
  auto* button = new QToolButton;
  button->setObjectName(name);
  button->setIcon(themeIcon(icon));
  button->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
  button->setCheckable(true);
  button->setFocusPolicy(Qt::StrongFocus);
  return button;
}

} // namespace

ComponentVotes::ComponentVotes(CloudCommunity* cloud, QWidget* parent) : QWidget(parent), m_cloud(cloud) {
  auto* layout = new QVBoxLayout(this);
  layout->setContentsMargins(0, 0, 0, 0);
  auto* row = new QHBoxLayout;
  m_up = voteButton(QStringLiteral("libraryVoteUp"), QStringLiteral("vote-up"));
  m_down = voteButton(QStringLiteral("libraryVoteDown"), QStringLiteral("vote-down"));
  m_report = new QPushButton(tr("Report…"));
  m_report->setObjectName(QStringLiteral("libraryReport"));
  m_report->setAutoDefault(false);
  m_report->setToolTip(tr("Tell what is wrong with this component"));
  row->addWidget(m_up);
  row->addWidget(m_down);
  row->addStretch(1);
  row->addWidget(m_report);
  layout->addLayout(row);
  m_openReports = new QLabel;
  m_openReports->setObjectName(QStringLiteral("libraryOpenReports"));
  m_openReports->setWordWrap(true);
  layout->addWidget(m_openReports);
  connect(m_up, &QToolButton::clicked, this, [this] { vote(1); });
  connect(m_down, &QToolButton::clicked, this, [this] { vote(-1); });
  connect(m_report, &QPushButton::clicked, this, &ComponentVotes::report);
  hide();
}

QList<QWidget*> ComponentVotes::fields() const { return {m_up, m_down, m_report}; }

QString ComponentVotes::shownKey() const { return m_component.isEmpty() ? QString() : keyOf(m_library, m_component); }

void ComponentVotes::setComponent(const QString& library, const QString& component, const QString& name) {
  const bool shown = m_cloud != nullptr && m_cloud->enabled() && !library.isEmpty() && !component.isEmpty();
  m_library = shown ? library : QString();
  m_component = shown ? component : QString();
  m_name = name;
  setVisible(shown);
  if (shown) {
    showVotes();
    askUnlessKnown();
  }
}

ComponentVotes::Asked ComponentVotes::asking() const {
  return Asked{m_cloud != nullptr && m_cloud->hasAccount(), m_counted};
}

void ComponentVotes::take(const QString& key, const cloudlibrary::Votes& votes, const Asked& asked) {
  // An answer asked for before the last vote was counted is older than it.
  if (m_known.value(key).counted <= asked.counted) {
    m_known.insert(key, Known{votes, asked.account, asked.counted});
  }
}

void ComponentVotes::learn(const QList<cloudlibrary::Component>& components, const Asked& asked) {
  for (const cloudlibrary::Component& component : components) {
    take(keyOf(component.library, component.key), component.votes, asked);
  }
  showVotes();
}

void ComponentVotes::forget() {
  m_known.clear();
  ask();
}

void ComponentVotes::askUnlessKnown() {
  const auto known = m_known.constFind(shownKey());
  if (known == m_known.constEnd() || known->account != m_cloud->hasAccount()) {
    ask();
  }
}

void ComponentVotes::ask() {
  const QString key = shownKey();
  if (key.isEmpty() || !m_cloud->enabled() || m_asked.contains(key)) {
    return;
  }
  m_asked.insert(key);
  const Asked asked = asking();
  const QPointer<ComponentVotes> self = this;
  m_cloud->command(cloudlibrary::componentCommand(m_cloud->service(), m_library, m_component),
                   [self, key, asked](const QJsonObject& answer) {
                     if (self == nullptr) {
                       return;
                     }
                     self->m_asked.remove(key);
                     const QString error = cloudlibrary::errorText(answer);
                     if (!error.isEmpty()) {
                       // Asked again the next time it is selected.
                       qInfo().noquote() << QStringLiteral("Community component votes of %1 not read: %2")
                                                .arg(key, logname::text(error));
                       return;
                     }
                     self->take(key, cloudlibrary::readVotes(answer), asked);
                     self->showVotes();
                   });
}

void ComponentVotes::showVotes() {
  const QString key = shownKey();
  if (key.isEmpty()) {
    return;
  }
  const auto known = m_known.constFind(key);
  const bool read = known != m_known.constEnd();
  const cloudlibrary::Votes votes = read ? known->votes : cloudlibrary::Votes();
  // The row keeps its place while the counts are read.
  m_up->setEnabled(read);
  m_down->setEnabled(read);
  const QString unread = tr("The votes are not read from MitCad Cloud yet");
  m_up->setToolTip(read ? tr("Vote this component up; press again to take the vote back") : unread);
  m_down->setToolTip(read ? tr("Vote this component down; press again to take the vote back") : unread);
  m_up->setText(read ? QString::number(votes.ups) : QStringLiteral("–"));
  m_down->setText(read ? QString::number(votes.downs) : QStringLiteral("–"));
  m_up->setChecked(votes.mine > 0);
  m_down->setChecked(votes.mine < 0);
  m_up->setAccessibleName(tr("Vote up, %n vote(s)", nullptr, votes.ups));
  m_down->setAccessibleName(tr("Vote down, %n vote(s)", nullptr, votes.downs));
  m_openReports->setText(tr("%n open report(s) on this component", nullptr, votes.openReports));
  m_openReports->setVisible(votes.openReports > 0);
  const QString line = read ? QStringLiteral("%1 %2 up%3, %4 down%5, %6 open reports")
                                  .arg(key)
                                  .arg(votes.ups)
                                  .arg(votes.mine > 0 ? QStringLiteral(" (mine)") : QString())
                                  .arg(votes.downs)
                                  .arg(votes.mine < 0 ? QStringLiteral(" (mine)") : QString())
                                  .arg(votes.openReports)
                            : QStringLiteral("%1 not read").arg(key);
  if (line != m_logged) {
    m_logged = line;
    qInfo().noquote() << QStringLiteral("Community component votes: %1").arg(line);
  }
}

void ComponentVotes::vote(int pressed) {
  // The button's own toggling undone: it shows the vote that is counted.
  showVotes();
  if (m_voting || shownKey().isEmpty()) {
    return;
  }
  const QPointer<ComponentVotes> self = this;
  if (!m_cloud->hasAccount()) {
    qInfo().noquote() << QStringLiteral("Community component vote needs a sign-in");
    if (sheetQuestion(this, tr("Vote"), tr("Voting needs a MitCad Cloud account.\n\nSign in now?")) !=
        QMessageBox::Yes) {
      return;
    }
    if (self == nullptr) {
      return;
    }
    m_cloud->signIn();
    if (self == nullptr || !m_cloud->hasAccount()) {
      return;
    }
  }
  const QString key = shownKey();
  const Known known = m_known.value(key);
  // Counts read without the account do not know its vote: the vote pressed
  // is sent, never taken back.
  const int value = cloudlibrary::nextVote(known.account ? known.votes.mine : 0, pressed);
  qInfo().noquote() << QStringLiteral("Community component vote: %1 %2")
                           .arg(key, value > 0   ? QStringLiteral("up")
                                     : value < 0 ? QStringLiteral("down")
                                                 : QStringLiteral("taken back"));
  m_voting = true;
  m_cloud->command(cloudlibrary::voteCommand(m_cloud->service(), m_library, m_component, value),
                   [self, key](const QJsonObject& answer) {
                     if (self == nullptr) {
                       return;
                     }
                     self->m_voting = false;
                     const QString error = cloudlibrary::voteErrorText(answer);
                     if (!error.isEmpty()) {
                       qInfo().noquote() << QStringLiteral("Community component vote refused: %1")
                                                .arg(logname::text(error));
                       self->askUnlessKnown();
                       sheetWarning(self, tr("Vote"), tr("Your vote was not counted. %1").arg(error));
                       return;
                     }
                     const int openReports = self->m_known.value(key).votes.openReports;
                     ++self->m_counted;
                     self->m_known.insert(
                         key, Known{cloudlibrary::readVotes(answer, openReports), true, self->m_counted});
                     self->showVotes();
                   });
}

void ComponentVotes::report() {
  if (shownKey().isEmpty()) {
    return;
  }
  const QPointer<ComponentVotes> self = this;
  ComponentReportDialog dialog(m_cloud, m_library, m_component, m_name, m_size ? m_size() : QString(), this);
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted || self == nullptr) {
    return;
  }
  // Its count of open reports now.
  ask();
  sheetInformation(this, tr("Report"), dialog.sentText());
}

} // namespace mitcad
