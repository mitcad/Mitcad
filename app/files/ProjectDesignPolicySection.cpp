// SPDX-License-Identifier: MIT
#include "ProjectDesignPolicySection.hpp"

#include <algorithm>
#include <exception>
#include <utility>

#include <QCheckBox>
#include <QComboBox>
#include <QCoreApplication>
#include <QFormLayout>
#include <QJsonValue>
#include <QLabel>
#include <QStringList>
#include <QTimer>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/Json.hpp"
#include "../platform/MacDialogs.hpp"
#include "NewDesignPreset.hpp"
#include "Projects.hpp"
#include "mitcad_bridge/lib.h"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// The texts in the context ProjectSettings, beside the dialog's own.
struct Text {
  Q_DECLARE_TR_FUNCTIONS(ProjectSettings)
};

// The most designs the report names; the count covers them all.
constexpr int kNamed = 8;

// A command of the project in `root` on this thread (no network); a
// failure as {"error": {"class": "other", "message"}}.
QJsonObject command(const QString& root, const QJsonObject& command) {
  try {
    const rust::Box<Project> project = open_project(rustStr(root.toUtf8()));
    return parseObject(project->command(rustStr(compactJson(command))));
  } catch (const std::exception& e) {
    return {{QStringLiteral("error"), QJsonObject{{QStringLiteral("class"), QStringLiteral("other")},
                                                  {QStringLiteral("message"), errorText(e)},
                                                  {QStringLiteral("detail"), QString()}}}};
  }
}

// An object name's part for a preset: its id, or "own" for an own one.
QString objectPart(const QString& id) { return isBuiltInDesignPresetId(id) ? id : QStringLiteral("own"); }

} // namespace

ProjectDesignPolicySection::ProjectDesignPolicySection(QString root, Host host, QWidget* parent)
    : QGroupBox(Text::tr("Design policy (saved as a version)"), parent), m_root(std::move(root)),
      m_host(std::move(host)) {
  setObjectName(QStringLiteral("projectDesignPolicy"));
  mac::styleSection(this);
  auto* form = new QFormLayout(this);
  m_default = new QComboBox;
  m_default->setObjectName(QStringLiteral("projectDesignPolicyDefault"));
  m_default->setToolTip(Text::tr("The preset New Design starts the project's designs with"));
  // No mnemonics in this section: every letter of its texts is taken by
  // the dialog's other controls (docs/ui-conventions.md, Mnemonics).
  auto* defaultLabel = new QLabel(Text::tr("Default preset:"));
  defaultLabel->setBuddy(m_default);
  form->addRow(defaultLabel, m_default);
  m_enforced = new QCheckBox(Text::tr("Enforce: designs keep to the allowed presets"));
  m_enforced->setObjectName(QStringLiteral("projectDesignPolicyEnforced"));
  m_enforced->setToolTip(Text::tr("Refuses a change that takes a design's Root beyond the allowed presets"));
  form->addRow(m_enforced);
  m_allowedBox = new QWidget;
  m_allowedLayout = new QVBoxLayout(m_allowedBox);
  m_allowedLayout->setContentsMargins(0, 0, 0, 0);
  form->addRow(Text::tr("Allowed presets:"), m_allowedBox);
  m_report = new QLabel;
  m_report->setObjectName(QStringLiteral("projectDesignPolicyReport"));
  m_report->setWordWrap(true);
  m_report->setTextFormat(Qt::PlainText);
  m_report->setTextInteractionFlags(Qt::TextSelectableByMouse);
  form->addRow(m_report);
  connect(m_default, &QComboBox::currentIndexChanged, this, [this] { changed(); });
  connect(m_enforced, &QCheckBox::toggled, this, [this] { changed(); });
}

void ProjectDesignPolicySection::changed() {
  // Written after the control's signal: the write reads the section again,
  // which fills the list and the check boxes anew.
  if (!m_reading) {
    QTimer::singleShot(0, this, [this] { write(); });
  }
}

QStringList ProjectDesignPolicySection::presetIds() const {
  QStringList ids = newDesignPresetIds().mid(1);
  for (const QJsonValue& value : m_projectPresets) {
    const QString name = value.toObject().value(QStringLiteral("name")).toString();
    bool known = false;
    for (const QString& id : std::as_const(ids)) {
      known = known || id.compare(name, Qt::CaseInsensitive) == 0;
    }
    if (!name.isEmpty() && !known) {
      ids << name;
    }
  }
  return ids;
}

QString ProjectDesignPolicySection::label(const QString& id) const { return newDesignPresetLabel(id); }

void ProjectDesignPolicySection::read(const QJsonObject& shared) {
  m_reading = true;
  const ProjectDesignPolicy policy = projectDesignPolicyOf(shared);
  m_projectPresets = policy.presets;
  m_default->clear();
  m_default->addItem(Text::tr("None"), QString());
  m_default->setItemData(0, Text::tr("New designs start with each person's own choice, and keep any policy"),
                         Qt::ToolTipRole);
  for (const QString& id : presetIds()) {
    m_default->addItem(label(id), id);
  }
  m_default->setCurrentIndex(policy.present ? std::max(0, m_default->findData(policy.defaultPreset)) : 0);
  m_enforced->setChecked(policy.enforced);
  m_enforced->setEnabled(policy.present);
  for (QCheckBox* box : std::as_const(m_allowed)) {
    box->deleteLater();
  }
  m_allowed.clear();
  for (const QString& id : presetIds()) {
    auto* box = new QCheckBox(label(id));
    box->setObjectName(QStringLiteral("projectDesignPolicyAllowed_%1").arg(objectPart(id)));
    box->setProperty("preset", id);
    box->setChecked(policy.enforced ? policy.allowed.contains(id) : id == policy.defaultPreset);
    connect(box, &QCheckBox::toggled, this, [this] { changed(); });
    m_allowedLayout->addWidget(box);
    m_allowed.append(box);
  }
  showAllowed();
  m_reading = false;
  readReport();
}

void ProjectDesignPolicySection::showAllowed() {
  const QString chosen = m_default->currentData().toString();
  const bool enforced = m_enforced->isChecked() && !chosen.isEmpty();
  for (QCheckBox* box : std::as_const(m_allowed)) {
    // The default preset is always one of them.
    const bool isDefault = box->property("preset").toString() == chosen;
    box->setEnabled(enforced && !isDefault);
    if (isDefault) {
      box->setChecked(true);
    }
    box->setToolTip(isDefault ? Text::tr("The default preset is always allowed")
                              : Text::tr("Designs of this preset are allowed in the project"));
  }
  m_allowedBox->setEnabled(enforced);
}

void ProjectDesignPolicySection::readReport() {
  const QJsonObject report = command(m_root, {{QStringLiteral("cmd"), QStringLiteral("design_policy_report")}});
  if (!errorClassOf(report).isEmpty()) {
    m_report->setText(Text::tr("The project's designs could not be checked: %1").arg(errorMessageOf(report)));
    return;
  }
  const ProjectDesignPolicy policy =
      projectDesignPolicyOf(QJsonObject{{QStringLiteral("design_policy"), report.value(QStringLiteral("policy"))}});
  const int designs = report.value(QStringLiteral("designs")).toInt();
  const int notMatching = report.value(QStringLiteral("not_matching")).toInt();
  QStringList names;
  for (const QJsonValue& value : report.value(QStringLiteral("designs_not_matching")).toArray()) {
    const QJsonObject design = value.toObject();
    const QString preset = design.value(QStringLiteral("preset")).toString();
    names << QStringLiteral("%1 (%2)").arg(design.value(QStringLiteral("path")).toString(),
                                           preset.isEmpty() ? Text::tr("other settings") : label(preset));
  }
  QString text;
  if (!policy.present) {
    text = Text::tr("No design policy: each design keeps its own.");
  } else if (!policy.enforced) {
    text = Text::tr("A template only: new designs start as %1, and their policies can be changed freely.")
               .arg(label(policy.defaultPreset));
  } else if (notMatching == 0) {
    text = Text::tr("All %n design(s) of the project match the policy.", nullptr, designs);
  } else {
    const QStringList shown = names.mid(0, kNamed);
    // The plural count is the only number in the text: a translation's
    // singular form may say it in words, and no other placeholder may go.
    text = Text::tr("%n design(s) of the project do not match the policy: %1%2. They stay as they are; open each "
                    "one and change its Root to an allowed preset in Design Policy. Until then only changes toward "
                    "the policy are accepted in them.",
                    nullptr, notMatching)
               .arg(shown.join(QStringLiteral(", ")),
                    names.size() > kNamed ? Text::tr(" and %n more", nullptr, notMatching - kNamed) : QString());
  }
  m_report->setText(text);
  // For UI tests: the section as shown.
  qInfo().noquote() << QStringLiteral("Project Settings design policy: %1; %2 of %3 designs do not match%4")
                           .arg(policy.present ? policy.summary : QStringLiteral("none"))
                           .arg(notMatching)
                           .arg(designs)
                           .arg(names.isEmpty() ? QString()
                                : QStringLiteral(": ") + logname::file(names).join(QStringLiteral(", ")));
}

void ProjectDesignPolicySection::write() {
  // The default preset checked among the allowed ones, without another write.
  m_reading = true;
  showAllowed();
  m_reading = false;
  const QString author = m_host.author ? m_host.author() : QString();
  if (author.isEmpty()) {
    if (m_host.problem) {
      m_host.problem(Text::tr("A change for everyone is recorded as a version: give the project's author first."));
    }
    if (m_host.written) {
      m_host.written(QString()); // the fields as the project has them
    }
    return;
  }
  const QString chosen = m_default->currentData().toString();
  QJsonValue policy;
  if (!chosen.isEmpty()) {
    QJsonArray allowed;
    QStringList used{chosen};
    for (QCheckBox* box : std::as_const(m_allowed)) {
      if (box->isChecked()) {
        allowed.append(box->property("preset").toString());
        used << box->property("preset").toString();
      }
    }
    // The own presets it uses, by value: the user's own, else as the
    // project stores them.
    QJsonArray presets;
    for (const QString& id : std::as_const(used)) {
      if (isBuiltInDesignPresetId(id)) {
        continue;
      }
      bool found = false;
      for (const OwnDesignPreset& own : ownDesignPresets()) {
        if (!found && own.name == id) {
          presets.append(QJsonObject{{QStringLiteral("name"), own.name}, {QStringLiteral("policy"), own.policy}});
          found = true;
        }
      }
      for (const QJsonValue& stored : std::as_const(m_projectPresets)) {
        if (!found && stored.toObject().value(QStringLiteral("name")).toString() == id) {
          presets.append(stored);
          found = true;
        }
      }
    }
    policy = QJsonObject{{QStringLiteral("default"), chosen},
                         {QStringLiteral("enforced"), m_enforced->isChecked()},
                         {QStringLiteral("allowed"), allowed},
                         {QStringLiteral("presets"), presets}};
  }
  const QJsonObject answer =
      command(m_root, {{QStringLiteral("cmd"), QStringLiteral("set_project_settings")},
                       {QStringLiteral("shared"), QJsonObject{{QStringLiteral("design_policy"), policy}}},
                       {QStringLiteral("author"), author}});
  if (!errorClassOf(answer).isEmpty()) {
    qInfo().noquote() << QStringLiteral("Project Settings: design policy refused: %1")
                             .arg(logname::text(errorMessageOf(answer)));
    if (m_host.problem) {
      m_host.problem(errorMessageOf(answer));
    }
    if (m_host.written) {
      m_host.written(QString());
    }
    return;
  }
  if (m_host.problem) {
    m_host.problem(QString());
  }
  const QString commit = answer.value(QStringLiteral("commit")).toString();
  qInfo().noquote() << QStringLiteral("Project Settings: design policy %1, recorded: %2")
                           .arg(chosen.isEmpty() ? QStringLiteral("none")
                                                 : projectDesignPolicyOf(answer.value(QStringLiteral("shared")).toObject())
                                                           .defaultPreset +
                                                       (m_enforced->isChecked() ? QStringLiteral(", enforced")
                                                                                : QStringLiteral(", soft")),
                                commit.isEmpty() ? QStringLiteral("no change") : commit.left(7));
  if (m_host.written) {
    m_host.written(commit);
  }
}

} // namespace mitcad
