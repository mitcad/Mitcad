// SPDX-License-Identifier: MIT
#include "CloudPreferences.hpp"

#include <utility>

#include <QCheckBox>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QLabel>
#include <QLocale>
#include <QPushButton>
#include <QSignalBlocker>
#include <QStyle>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/Theme.hpp"
#include "CloudClient.hpp"
#include "CloudConsent.hpp"
#include "CloudService.hpp"

namespace mitcad {
namespace {

// A quieter line under a control: what it means, what turning it off does.
QLabel* noteLabel(const QString& text) {
  auto* label = new QLabel(text);
  label->setWordWrap(true);
  // A platform's placeholder text can be under 4.5:1 (mitcad#6413).
  setRoleStyleSheet(label, ColorRole::TextSecondary);
  return label;
}

QString link(const QString& url, const QString& text) {
  return QStringLiteral("<a href=\"%1\">%2</a>").arg(url.toHtmlEscaped(), text.toHtmlEscaped());
}

} // namespace

CloudPreferencesBox::CloudPreferencesBox(Host host, QWidget* parent)
    : QGroupBox(tr("MitCad Cloud"), parent), m_host(std::move(host)) {
  auto* layout = new QVBoxLayout(this);
  m_enabled = new QCheckBox(tr("&Connect to MitCad Cloud"));
  m_enabled->setObjectName(QStringLiteral("preferencesCloudEnabled"));
  m_enabled->setToolTip(tr("Signs in to MitCad Cloud in your browser; while this is off, MitCad does not contact it"));
  layout->addWidget(m_enabled);
  // What follows stands under the box's text, not under its indicator.
  const int indent = style()->pixelMetric(QStyle::PM_IndicatorWidth, nullptr, m_enabled) +
                     style()->pixelMetric(QStyle::PM_CheckBoxLabelSpacing, nullptr, m_enabled);
  auto* under = new QVBoxLayout;
  under->setContentsMargins(indent, 0, 0, 0);
  layout->addLayout(under);
  under->addWidget(noteLabel(tr("For feedback with files, cloud projects, libraries and settings sync. While this is "
                                "off, MitCad does not contact MitCad Cloud.")));

  m_rows = new QFormLayout;
  under->addLayout(m_rows);
  m_account = new QLabel;
  m_account->setObjectName(QStringLiteral("preferencesCloudAccount"));
  m_account->setTextFormat(Qt::PlainText);
  m_signIn = new QPushButton(tr("Sign &In…"));
  m_signIn->setObjectName(QStringLiteral("preferencesCloudSignIn"));
  m_signIn->setAutoDefault(false);
  m_signIn->setToolTip(tr("Signs in to MitCad Cloud in your browser"));
  m_accountRow = new QWidget;
  auto* accountLayout = new QHBoxLayout(m_accountRow);
  accountLayout->setContentsMargins(0, 0, 0, 0);
  accountLayout->addWidget(m_account);
  accountLayout->addWidget(m_signIn);
  accountLayout->addStretch(1);
  m_rows->addRow(tr("Account:"), m_accountRow);

  const QString service = cloudServiceAddress();
  auto* address = new QLabel(service);
  address->setObjectName(QStringLiteral("preferencesCloudService"));
  address->setTextFormat(Qt::PlainText);
  address->setTextInteractionFlags(Qt::TextSelectableByMouse);
  if (const QString note = cloudServiceNote(service); !note.isEmpty()) {
    // A test build talking to another service (--cloud-service).
    address->setToolTip(note);
    address->setText(tr("%1 (not the default)").arg(service));
  }
  m_rows->addRow(tr("Service:"), address);

  m_terms = new QLabel;
  m_terms->setObjectName(QStringLiteral("preferencesCloudTerms"));
  m_terms->setTextFormat(Qt::RichText);
  m_terms->setWordWrap(true);
  m_terms->setOpenExternalLinks(true);
  m_rows->addRow(tr("Terms:"), m_terms);

  under->addWidget(noteLabel(tr("Turning it off signs this computer out and stops every upload. Your cloud projects "
                                "stay on the service; their working copies stay on this computer.")));

  connect(m_enabled, &QCheckBox::toggled, this, &CloudPreferencesBox::toggled);
  connect(m_signIn, &QPushButton::clicked, this, [this] {
    if (m_host.turnOn) {
      m_host.turnOn();
    }
    refresh();
  });
  connect(&CloudConsent::instance(), &CloudConsent::enabledChanged, this, &CloudPreferencesBox::refresh);
  refresh();
}

void CloudPreferencesBox::accountChanged() { refresh(); }

void CloudPreferencesBox::toggled(bool on) {
  qInfo().noquote() << QStringLiteral("Preferences: MitCad Cloud %1").arg(on ? QStringLiteral("on")
                                                                              : QStringLiteral("off"));
  // Checking is the step that connects: the sign-in, which accepts the
  // terms (no second question); unchecking signs this computer out.
  if (on) {
    if (m_host.turnOn) {
      m_host.turnOn();
    } else {
      setCloudEnabled(true);
    }
  } else if (m_host.turnOff) {
    m_host.turnOff();
  } else {
    setCloudEnabled(false);
  }
  refresh();
  emit changed();
}

void CloudPreferencesBox::refresh() {
  const bool on = cloudEnabled();
  {
    const QSignalBlocker blocker(m_enabled);
    m_enabled->setChecked(on);
  }
  const QString account = on && m_host.account ? m_host.account() : QString();
  m_account->setText(account.isEmpty() ? tr("Not signed in") : account);
  m_signIn->setVisible(account.isEmpty());
  m_rows->setRowVisible(m_accountRow, on);
  const QString service = cloudServiceAddress();
  const QString terms = link(cloudTermsUrl(service), tr("Terms of Service"));
  const QString privacy = link(cloudPrivacyUrl(service), tr("Privacy Notice"));
  const QDate accepted = cloudTermsAccepted();
  if (on && accepted.isValid()) {
    m_terms->setText(tr("Accepted %1 when you connected · %2 · %3")
                         .arg(QLocale().toString(accepted, QStringLiteral("d MMMM yyyy")).toHtmlEscaped(), terms,
                              privacy));
  } else {
    m_terms->setText(tr("Connecting accepts the %1; see the %2.").arg(terms, privacy));
  }
}

} // namespace mitcad
