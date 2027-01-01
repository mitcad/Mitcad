// SPDX-License-Identifier: MIT
#include "CloudInstructions.hpp"

#include <functional>

#include <QCheckBox>
#include <QCoreApplication>
#include <QDialog>
#include <QDialogButtonBox>
#include <QDir>
#include <QDirIterator>
#include <QFile>
#include <QFileInfo>
#include <QHBoxLayout>
#include <QJsonArray>
#include <QJsonDocument>
#include <QLabel>
#include <QPushButton>
#include <QRegularExpression>
#include <QSettings>
#include <QStringList>
#include <QVBoxLayout>
#include <QtLogging>

#include "AgentContent.hpp"
#include "AgentContentDialogs.hpp"

namespace mitcad::agent {

namespace {

// The marker of a project folder.
const QString kMarker = QStringLiteral(".mitcad/project.json");
// QSettings: the digests of instructions written on this computer.
const QString kAuthoredKey = QStringLiteral("agentContent/authoredHere");
// How many such digests are remembered (the newest).
constexpr int kAuthoredKept = 500;
// How many design files a project's look reads at most.
constexpr int kDesignsLooked = 300;
// The largest file read for its instructions.
constexpr qint64 kLargestRead = 64LL << 20;

// As the core keeps them (normalized_instructions): line ends as \n, the
// trailing white space dropped, empty when only white space.
QString keptText(QString text) {
  text.replace(QStringLiteral("\r\n"), QStringLiteral("\n"));
  text.replace(QLatin1Char('\r'), QLatin1Char('\n'));
  while (!text.isEmpty() && text.back().isSpace()) {
    text.chop(1);
  }
  return text.trimmed().isEmpty() ? QString() : text;
}

QJsonObject jsonFile(const QString& path) {
  QFile file(path);
  if (file.size() > kLargestRead || !file.open(QIODevice::ReadOnly)) {
    return {};
  }
  return QJsonDocument::fromJson(file.readAll()).object();
}

QString clean(const QString& root) { return QDir::cleanPath(QFileInfo(root).absoluteFilePath()); }

// Each design file of the project at `root`, not those MitCad and Git keep
// for themselves, until `take` returns false.
void eachDesign(const QString& root, const std::function<bool(const QString& path)>& take) {
  QDirIterator it(root, {QStringLiteral("*.mitcad")}, QDir::Files, QDirIterator::Subdirectories);
  while (it.hasNext()) {
    const QString path = it.next();
    const QString inside = path.mid(root.size());
    if (inside.contains(QStringLiteral("/.mitcad/")) || inside.contains(QStringLiteral("/.git/"))) {
      continue;
    }
    if (!take(path)) {
      return;
    }
  }
}

// The text shown in a preview: each scope under its heading, as Markdown
// shown safely.
QString previewText(const QString& project, const QList<QPair<QString, QString>>& designs,
                    const QString& projectHeading) {
  QStringList parts;
  if (!project.isEmpty()) {
    parts << QStringLiteral("## %1\n\n%2").arg(projectHeading, project);
  }
  for (const auto& design : designs) {
    parts << QStringLiteral("## %1\n\n%2")
                 .arg(QCoreApplication::translate("mitcad::agent::CloudInstructions", "Design Instructions: %1")
                          .arg(QFileInfo(design.first).fileName()),
                      design.second);
  }
  return parts.join(QStringLiteral("\n\n"));
}

// A dialog with the text to be seen, kept from agents.
void showPreview(QWidget* parent, const QString& title, const QString& intro, const QString& text) {
  QDialog dialog(parent);
  dialog.setWindowTitle(title);
  dialog.setObjectName(QStringLiteral("instructionsPreview"));
  markPrivateFromAgents(&dialog);
  auto* layout = new QVBoxLayout(&dialog);
  auto* introLabel = new QLabel(intro);
  introLabel->setWordWrap(true);
  introLabel->setTextFormat(Qt::PlainText);
  layout->addWidget(introLabel);
  auto* view = new SafeMarkdownView;
  view->setObjectName(QStringLiteral("instructionsPreviewText"));
  view->setMarkdownText(text);
  layout->addWidget(view, 1);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Close);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  layout->addWidget(buttons);
  dialog.resize(640, 480);
  dialog.exec();
}

} // namespace

QString projectInstructionsAt(const QString& root) {
  if (root.isEmpty()) {
    return {};
  }
  return keptText(jsonFile(QDir(root).filePath(kMarker)).value(QStringLiteral("instructions")).toString());
}

QString designInstructionsIn(const QString& design) {
  if (design.isEmpty()) {
    return {};
  }
  return keptText(jsonFile(design).value(QStringLiteral("design_instructions")).toString());
}

QString notebookPreview(const QJsonObject& design) {
  const QJsonObject notebook = design.value(QStringLiteral("notebook")).toObject();
  const auto names = [&notebook](const char* list) {
    QStringList out;
    for (const QJsonValue& entry : notebook.value(QLatin1String(list)).toArray()) {
      out << QStringLiteral("- %1").arg(entry.toObject().value(QStringLiteral("name")).toString());
    }
    return out;
  };
  // A to-do's marker at the end of its line: MitCad never shows it.
  static const QRegularExpression kMarkers(QStringLiteral(" \\^C\\d+$"), QRegularExpression::MultilineOption);
  QStringList parts;
  for (const QJsonValue& entry : notebook.value(QStringLiteral("pages")).toArray()) {
    const QJsonObject page = entry.toObject();
    const QString folder = page.value(QStringLiteral("folder")).toString();
    const QString name = page.value(QStringLiteral("name")).toString();
    parts << QStringLiteral("## %1\n\n%2")
                 .arg(folder.isEmpty() ? name : QStringLiteral("%1/%2").arg(folder, name),
                      page.value(QStringLiteral("text")).toString().remove(kMarkers));
  }
  if (const QStringList places = names("places"); !places.isEmpty()) {
    parts << QStringLiteral("## %1\n\n%2").arg(QCoreApplication::translate("mitcad::agent::CloudInstructions", "Named Places"), places.join(QLatin1Char('\n')));
  }
  if (const QStringList files = names("files"); !files.isEmpty()) {
    parts << QStringLiteral("## %1\n\n%2").arg(QCoreApplication::translate("mitcad::agent::CloudInstructions", "Pictures and Files"), files.join(QLatin1Char('\n')));
  }
  return parts.join(QStringLiteral("\n\n"));
}

QString projectRootOf(const QString& design) {
  QDir dir = QFileInfo(design).absoluteDir();
  for (int depth = 0; depth < 64; ++depth) {
    if (QFileInfo(dir.filePath(kMarker)).isFile()) {
      return clean(dir.path());
    }
    if (!dir.cdUp()) {
      break;
    }
  }
  return {};
}

FoundInstructions instructionsAt(const QString& root, const QString& design) {
  FoundInstructions found;
  found.project = projectInstructionsAt(root);
  auto look = [&found](const QString& path) {
    const QString text = designInstructionsIn(path);
    if (!text.isEmpty()) {
      found.designs.append({path, text});
    }
  };
  if (!design.isEmpty()) {
    look(QFileInfo(design).isAbsolute() ? design : QDir(root).filePath(design));
    return found;
  }
  if (root.isEmpty()) {
    return found;
  }
  int looked = 0;
  eachDesign(root, [&](const QString& path) {
    look(path);
    return ++looked < kDesignsLooked;
  });
  return found;
}

void noteAuthoredHere(const QString& text) {
  const QString kept = keptText(text);
  if (kept.isEmpty()) {
    return;
  }
  QSettings settings;
  QStringList authored = settings.value(kAuthoredKey).toStringList();
  const QString digest = AgentContent::instructionsDigest(kept);
  authored.removeAll(digest);
  authored.prepend(digest);
  while (authored.size() > kAuthoredKept) {
    authored.removeLast();
  }
  settings.setValue(kAuthoredKey, authored);
}

bool authoredHere(const QString& text) {
  const QString kept = keptText(text);
  return !kept.isEmpty() &&
         QSettings().value(kAuthoredKey).toStringList().contains(AgentContent::instructionsDigest(kept));
}

bool knownHere(const QString& root, const FoundInstructions& found) {
  AgentContent& content = AgentContent::instance();
  const QString project = AgentContent::projectSource(root);
  auto approved = [&content, &project](const QString& design, const QString& projectText, const QString& designText,
                                       const QString& scope) {
    AgentDocument document;
    document.document = QStringLiteral("cloud-open");
    document.designSource = AgentContent::designSource(design, QStringLiteral("cloud-open"));
    document.projectSource = project;
    document.projectInstructions = projectText;
    document.designInstructions = designText;
    const QJsonObject answer = AgentContent::instructionsAnswer(content.disclosure(document));
    return authoredHere(scope == QStringLiteral("project") ? projectText : designText) ||
           answer.value(scope).toObject().value(QStringLiteral("status")).toString() ==
               QStringLiteral("approved");
  };
  if (!found.project.isEmpty() && !approved(QString(), found.project, QString(), QStringLiteral("project"))) {
    return false;
  }
  for (const auto& design : found.designs) {
    if (!approved(design.first, QString(), design.second, QStringLiteral("design"))) {
      return false;
    }
  }
  return true;
}

QStringList designsWithoutInstructions(const QString& root, const QString& design, const QStringList& open) {
  if (!design.isEmpty()) {
    return {QFileInfo(design).isAbsolute() ? QDir::cleanPath(design) : QDir(root).absoluteFilePath(design)};
  }
  QStringList openFiles;
  for (const QString& path : open) {
    openFiles << QFileInfo(path).canonicalFilePath();
  }
  QStringList designs;
  eachDesign(root, [&](const QString& path) {
    if (!openFiles.contains(QFileInfo(path).canonicalFilePath())) {
      designs << path;
    }
    return true;
  });
  return designs;
}

QString withoutScopeText(const QString& design, bool someOpen) {
  if (!design.isEmpty()) {
    return QCoreApplication::translate("mitcad::agent::CloudInstructions",
                                       "Open Without AI Instructions keeps the project's instructions and the "
                                       "design's own from AI assistants in %1, on this computer. Other designs of the "
                                       "project stay as they are.")
        .arg(QFileInfo(design).completeBaseName());
  }
  QString text = QCoreApplication::translate("mitcad::agent::CloudInstructions",
                                             "Open Without AI Instructions keeps the project's instructions and each "
                                             "design's own from AI assistants in every design of the project, on this "
                                             "computer.");
  if (someOpen) {
    text += QLatin1Char(' ') + QCoreApplication::translate("mitcad::agent::CloudInstructions",
                                                           "Designs of the project that are open now stay as they are.");
  }
  return text;
}

CloudOpenChoice askCloudOpen(QWidget* parent, const QString& name, const QString& scope,
                             const FoundInstructions& found) {
  QDialog dialog(parent);
  dialog.setWindowTitle(QCoreApplication::translate("mitcad::agent::CloudInstructions", "Instructions for AI Assistants"));
  dialog.setObjectName(QStringLiteral("cloudInstructionsWarning"));
  markPrivateFromAgents(&dialog);
  auto* layout = new QVBoxLayout(&dialog);
  auto* text = new QLabel(
      QCoreApplication::translate(
          "mitcad::agent::CloudInstructions",
          "%1 holds instructions for AI assistants written on another computer or of unknown origin. They "
          "can try to steer an assistant. Preview them before an assistant may read them, or open it "
          "without them: the text stays in the files, and you can enable it later in Review AI Assistant "
          "Content.")
          .arg(name));
  text->setWordWrap(true);
  text->setTextFormat(Qt::PlainText);
  layout->addWidget(text);
  auto* disables = new QLabel(scope);
  disables->setObjectName(QStringLiteral("cloudInstructionsScope"));
  disables->setWordWrap(true);
  disables->setTextFormat(Qt::PlainText);
  layout->addWidget(disables);
  auto* buttons = new QDialogButtonBox;
  QPushButton* preview = buttons->addButton(
      QCoreApplication::translate("mitcad::agent::CloudInstructions", "Preview Instructions…"),
      QDialogButtonBox::HelpRole);
  QPushButton* without = buttons->addButton(
      QCoreApplication::translate("mitcad::agent::CloudInstructions", "Open Without AI Instructions"),
      QDialogButtonBox::AcceptRole);
  QPushButton* open =
      buttons->addButton(QCoreApplication::translate("mitcad::agent::CloudInstructions", "Open"),
                         QDialogButtonBox::AcceptRole);
  buttons->addButton(QDialogButtonBox::Cancel);
  without->setDefault(true);
  CloudOpenChoice choice = CloudOpenChoice::Cancel;
  QObject::connect(preview, &QPushButton::clicked, &dialog, [&dialog, &found, name] {
    showPreview(&dialog, QCoreApplication::translate("mitcad::agent::CloudInstructions", "Preview Instructions"),
                QCoreApplication::translate("mitcad::agent::CloudInstructions",
                                            "The instructions stored in %1, shown as text: nothing in them "
                                            "is opened or loaded.")
                    .arg(name),
                previewText(found.project, found.designs,
                            QCoreApplication::translate("mitcad::agent::CloudInstructions", "Project Instructions")));
  });
  QObject::connect(without, &QPushButton::clicked, &dialog, [&dialog, &choice] {
    choice = CloudOpenChoice::OpenWithoutInstructions;
    dialog.accept();
  });
  QObject::connect(open, &QPushButton::clicked, &dialog, [&dialog, &choice] {
    choice = CloudOpenChoice::Open;
    dialog.accept();
  });
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  layout->addWidget(buttons);
  dialog.exec();
  qInfo().noquote() << QStringLiteral("AI assistant content: a MitCad Cloud project with instructions of "
                                      "unknown origin opened %1")
                           .arg(choice == CloudOpenChoice::Open                    ? QStringLiteral("as it is")
                                : choice == CloudOpenChoice::OpenWithoutInstructions ? QStringLiteral("without them")
                                                                                     : QStringLiteral("not at all"));
  return choice;
}

PublishInstructionsChoice::PublishInstructionsChoice(QWidget* parent) : QWidget(parent) {
  setObjectName(QStringLiteral("publishInstructionsChoice"));
  auto* layout = new QVBoxLayout(this);
  layout->setContentsMargins(0, 0, 0, 0);
  layout->setSpacing(3);
  m_intro = new QLabel(tr("Instructions for AI assistants and the Notebook go only when you include them."));
  m_intro->setWordWrap(true);
  m_intro->setTextFormat(Qt::PlainText);
  layout->addWidget(m_intro);
  m_includeProject = new QCheckBox(tr("Include the project's instructions"));
  m_includeProject->setObjectName(QStringLiteral("publishIncludeProjectInstructions"));
  m_includeDesign = new QCheckBox(tr("Include the design's instructions"));
  m_includeDesign->setObjectName(QStringLiteral("publishIncludeDesignInstructions"));
  m_includeNotebook = new QCheckBox(tr("Include the design's Notebook"));
  m_includeNotebook->setObjectName(QStringLiteral("publishIncludeNotebook"));
  m_includeNotebook->setToolTip(
      tr("Its pages, Named Places, pictures and files, on drawings too; the to-dos go with every copy"));
  auto* instructions = new QHBoxLayout;
  instructions->setSpacing(6);
  instructions->addWidget(m_includeProject);
  instructions->addWidget(m_includeDesign);
  instructions->addStretch(1);
  layout->addLayout(instructions);
  auto* row = new QHBoxLayout;
  row->setSpacing(6);
  row->addWidget(m_includeNotebook);
  row->addStretch(1);
  m_preview = new QPushButton(tr("Preview…"));
  m_preview->setObjectName(QStringLiteral("publishInstructionsPreview"));
  m_preview->setToolTip(tr("Shows exactly what goes with the copy"));
  row->addWidget(m_preview);
  layout->addLayout(row);
  connect(m_preview, &QPushButton::clicked, this, &PublishInstructionsChoice::preview);
  connect(m_includeProject, &QCheckBox::toggled, this, &PublishInstructionsChoice::updatePreview);
  connect(m_includeDesign, &QCheckBox::toggled, this, &PublishInstructionsChoice::updatePreview);
  connect(m_includeNotebook, &QCheckBox::toggled, this, &PublishInstructionsChoice::updatePreview);
  hide();
}

void PublishInstructionsChoice::setDesign(const QString& design) {
  m_design = designInstructionsIn(design);
  m_designName = QFileInfo(design).fileName();
  m_notebook = design.isEmpty() ? QString() : notebookPreview(jsonFile(design));
  m_project = projectInstructionsAt(projectRootOf(design));
  m_includeProject->setChecked(false);
  m_includeDesign->setChecked(false);
  m_includeNotebook->setChecked(false);
  m_includeProject->setVisible(!m_project.isEmpty());
  m_includeDesign->setVisible(!m_design.isEmpty());
  m_includeNotebook->setVisible(!m_notebook.isEmpty());
  setVisible(!m_project.isEmpty() || !m_design.isEmpty() || !m_notebook.isEmpty());
  updatePreview();
}

void PublishInstructionsChoice::clear() {
  m_design.clear();
  m_designName.clear();
  m_project.clear();
  m_notebook.clear();
  m_includeProject->setChecked(false);
  m_includeDesign->setChecked(false);
  m_includeNotebook->setChecked(false);
  hide();
}

void PublishInstructionsChoice::updatePreview() {
  m_preview->setEnabled(m_includeProject->isChecked() || m_includeDesign->isChecked() ||
                        m_includeNotebook->isChecked());
}

QJsonObject PublishInstructionsChoice::fields() const {
  QJsonObject fields;
  if (!m_design.isEmpty() && m_includeDesign->isChecked()) {
    fields.insert(QStringLiteral("design_instructions"), true);
  }
  if (!m_notebook.isEmpty() && m_includeNotebook->isChecked()) {
    fields.insert(QStringLiteral("notebook"), true);
  }
  if (!m_project.isEmpty() && m_includeProject->isChecked()) {
    fields.insert(QStringLiteral("project_instructions"), m_project);
  }
  return fields;
}

void PublishInstructionsChoice::preview() {
  const QString project = m_includeProject->isChecked() ? m_project : QString();
  QList<QPair<QString, QString>> designs;
  if (m_includeDesign->isChecked() && !m_design.isEmpty()) {
    designs.append({m_designName, m_design});
  }
  QStringList shown{previewText(project, designs, tr("Project Instructions"))};
  if (m_includeNotebook->isChecked()) {
    shown << m_notebook;
  }
  shown.removeAll(QString());
  showPreview(window(), tr("What Goes with the Copy"),
              tr("Exactly this goes with the copy, for everyone who can open it. Your approvals never go."),
              shown.join(QStringLiteral("\n\n")));
}

} // namespace mitcad::agent
