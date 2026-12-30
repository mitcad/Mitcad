// SPDX-License-Identifier: MIT
#ifdef _WIN32
#include <windows.h>
#else
#include <cerrno>
#include <unistd.h>
#endif

#include "F3dImport.hpp"

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <functional>
#include <initializer_list>
#include <memory>
#include <optional>
#include <string>
#include <thread>
#include <utility>

#include <QCloseEvent>
#include <QCommandLineParser>
#include <QCoreApplication>
#include <QDialog>
#include <QDialogButtonBox>
#include <QElapsedTimer>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QLabel>
#include <QMessageBox>
#include <QProcess>
#include <QProcessEnvironment>
#include <QProgressBar>
#include <QPushButton>
#include <QSaveFile>
#include <QSettings>
#include <QTimer>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/AppSettings.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/Json.hpp"
#include "../framework/ResultCache.hpp"
#include "../framework/WorkerEndText.hpp"
#include "mitcad_bridge/lib.h"

#include "../framework/Dialogs.hpp"
#include "FileDialogs.hpp"
#include "FileFormats.hpp"
#include "IamImport.hpp"
#include "IamMissingFiles.hpp"
#include "ImportHistoryChoice.hpp"
#include "ImportWorkerFailure.hpp"
#include "MissingFilesDialog.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// Seconds without progress after which the importer takes a geometry
// kernel call to hang (the model's hang_limit).
constexpr int kHangLimit = 90;

// Seconds a listing before the import (a design's references, a building
// project's links; mitcad#922) may take: a reader that runs longer is
// taken to hang, its process is ended, and the import goes on without the
// listing's dialogs. (A listing reads streams only, no geometry: a large
// package's takes seconds.)
constexpr int kListLimit = 300;

// The threads that evaluate an item's definitions at once (mitcad#95):
// the logical cores, at most 8 (more gain little: an item rarely has more
// definitions to try, and each worker holds its definition's memory).
int importThreads() {
  const unsigned cores = std::thread::hardware_concurrency();
  return static_cast<int>(std::clamp(cores, 1u, 8u));
}

bool writeFile(const QString& path, const QByteArray& data) {
  QSaveFile file(path);
  if (!file.open(QIODevice::WriteOnly)) {
    return false;
  }
  file.write(data);
  return file.commit();
}

// The application's requests on the worker's standard input, a line each,
// until it closes: "stop" (T1e) cancels the job of the import's document,
// which stops the import early; "answer keep" or "answer replace"
// (mitcad#283) answers the import's question (relayQuestions). Read
// without the C library's streams, whose locks the process's exit takes
// while this thread waits.
void readRequests(const std::shared_ptr<rust::Box<JobControl>>& control) {
  std::string pending;
  char buffer[256];
  for (;;) {
#ifdef _WIN32
    DWORD count = 0;
    if (ReadFile(GetStdHandle(STD_INPUT_HANDLE), buffer, static_cast<DWORD>(sizeof buffer), &count, nullptr) == 0 ||
        count == 0) {
      return;
    }
#else
    const ssize_t count = ::read(STDIN_FILENO, buffer, sizeof buffer);
    if (count < 0 && errno == EINTR) {
      continue;
    }
    if (count <= 0) {
      return;
    }
#endif
    pending.append(buffer, static_cast<std::size_t>(count));
    std::size_t end = 0;
    while ((end = pending.find('\n')) != std::string::npos) {
      // (Without the line's end and spaces around: cmd's echo leaves some.)
      const QByteArray request = QByteArray::fromStdString(pending.substr(0, end)).trimmed();
      pending.erase(0, end + 1);
      if (request == "stop" && !(*control)->is_cancelled()) {
        (*control)->cancel();
        std::printf("import-stopping\n");
        std::fflush(stdout);
      } else if (request.startsWith("answer ")) {
        (*control)->answer(rustStr(request.mid(7).trimmed()));
      }
    }
  }
}

// The import's question to the user (mitcad#283), printed once as a line
// "import-ask <question>" for the application, until `done`.
void relayQuestions(const std::shared_ptr<rust::Box<JobControl>>& control,
                    const std::shared_ptr<std::atomic<bool>>& done) {
  std::string asked;
  while (!done->load()) {
    const rust::String question = (*control)->question();
    const std::string text(question.data(), question.size());
    if (!text.empty() && text != asked) {
      std::printf("import-ask %s\n", text.c_str());
      std::fflush(stdout);
    }
    asked = text;
    std::this_thread::sleep_for(std::chrono::milliseconds(100));
  }
}

} // namespace

// ---------------------------------------------------------------------------
// The progress dialog

// The import's progress (T1e), modal to the window: the file, the timeline
// item being replayed of how many, the time so far, and two ways to end the
// import early. Esc and closing the dialog cancel the import; Enter and
// Space do nothing, as they were meant for the window.
class ImportProgress : public QDialog {
public:
  ImportProgress(QWidget* parent, std::function<void()> stop, std::function<void()> cancel)
      : QDialog(parent), m_stop(std::move(stop)), m_cancel(std::move(cancel)), m_file(new QLabel(this)),
        m_item(new QLabel(this)), m_bar(new QProgressBar(this)), m_time(new QLabel(this)) {
    setObjectName(QStringLiteral("importProgress"));
    setWindowTitle(F3dImport::tr("Import"));
    setWindowModality(Qt::WindowModal);
    setMinimumWidth(460);
    auto* layout = new QVBoxLayout(this);
    layout->addWidget(m_file);
    layout->addWidget(m_item);
    m_bar->setTextVisible(false);
    m_bar->setRange(0, 0); // busy until the worker counts the items
    layout->addWidget(m_bar);
    layout->addWidget(m_time);
    auto* buttons = new QDialogButtonBox(this);
    m_stopButton =
        buttons->addButton(F3dImport::tr("&Stop and Keep What Is Imported"), QDialogButtonBox::ActionRole);
    m_stopButton->setToolTip(F3dImport::tr("End the import now and keep what is imported"));
    QPushButton* cancelButton = buttons->addButton(F3dImport::tr("&Cancel Import"), QDialogButtonBox::RejectRole);
    cancelButton->setToolTip(F3dImport::tr("Discard the import; the open design stays as it is"));
    for (QPushButton* button : {m_stopButton, cancelButton}) {
      button->setAutoDefault(false);
      button->setDefault(false);
      button->setFocusPolicy(Qt::NoFocus);
    }
    connect(m_stopButton, &QPushButton::clicked, this, [this] {
      if (m_stop) {
        m_stop();
      }
    });
    connect(cancelButton, &QPushButton::clicked, this, [this] { reject(); });
    layout->addWidget(buttons);
  }

  void showProgress(const QString& file, const QString& item, int done, int items, const QString& time) {
    m_file->setText(file);
    m_item->setText(item);
    if (items > 0) {
      m_bar->setRange(0, items);
      m_bar->setValue(std::min(done, items));
    }
    m_time->setText(time);
  }

  // A stop was asked for: once is enough.
  void setStopping() { m_stopButton->setEnabled(false); }

  // The import its buttons stop and cancel: the next file of a batch's
  // (mitcad#1894), with the bar busy and Stop enabled again; empty: none
  // (the dialog between two imports).
  void setActions(std::function<void()> stop, std::function<void()> cancel) {
    m_stop = std::move(stop);
    m_cancel = std::move(cancel);
    m_stopButton->setEnabled(true);
    m_bar->setRange(0, 0);
  }

  // An import that cannot stop early (a FreeCAD document's bodies, an
  // .ipt part's) has only Cancel.
  void setStoppable(bool stoppable) { m_stopButton->setVisible(stoppable); }

protected:
  void reject() override {
    if (m_cancel) {
      m_cancel();
    }
  }

  void closeEvent(QCloseEvent* event) override {
    event->ignore();
    reject();
  }

private:
  std::function<void()> m_stop;
  std::function<void()> m_cancel;
  QLabel* m_file;
  QLabel* m_item;
  QProgressBar* m_bar;
  QLabel* m_time;
  QPushButton* m_stopButton = nullptr;
};

// ---------------------------------------------------------------------------
// The worker process

bool isImportWorker(int argc, char* argv[]) {
  for (int i = 1; i < argc; ++i) {
    if (std::strcmp(argv[i], "--import-worker") == 0) {
      return true;
    }
  }
  return false;
}

namespace {

// A FreeCAD document (.FCStd) rather than an .f3d design.
bool isFreeCadFile(const QString& path) {
  return QFileInfo(path).suffix().compare(QStringLiteral("fcstd"), Qt::CaseInsensitive) == 0;
}

// An .ipt part file or an .iam assembly (mitcad#60), both by import_ipt.
bool isIptFile(const QString& path) {
  const QString suffix = QFileInfo(path).suffix();
  return suffix.compare(QStringLiteral("ipt"), Qt::CaseInsensitive) == 0 ||
         suffix.compare(QStringLiteral("iam"), Qt::CaseInsensitive) == 0;
}

// An .iam assembly (mitcad#507: its parts with their design history or not).
bool isIamFile(const QString& path) {
  return QFileInfo(path).suffix().compare(QStringLiteral("iam"), Qt::CaseInsensitive) == 0;
}

// An IFC file or archive (mitcad#273), by import_ifc.
bool isIfcFile(const QString& path) {
  const QString suffix = QFileInfo(path).suffix();
  return suffix.compare(QStringLiteral("ifc"), Qt::CaseInsensitive) == 0 ||
         suffix.compare(QStringLiteral("ifczip"), Qt::CaseInsensitive) == 0;
}

// A building project or family file (mitcad#274), by import_rvt.
bool isRvtFile(const QString& path) {
  const QString suffix = QFileInfo(path).suffix().toLower();
  return suffix == QLatin1String("rvt") || suffix == QLatin1String("rfa") || suffix == QLatin1String("rte") ||
         suffix == QLatin1String("rft");
}

// A SolidCraft design (mitcad#450), by import_solidcraft: .sc too
// (mitcad#1622), which the import refuses unless its format key is
// SolidCraft's.
bool isSolidcraftFile(const QString& path) {
  const QString suffix = QFileInfo(path).suffix().toLower();
  return suffix == QLatin1String("sc") || suffix == QLatin1String("solidcraft") ||
         suffix == QLatin1String("solvecraft");
}

// A drawing's 3D content (mitcad#453), by import_dwg.
bool isDwgFile(const QString& path) {
  return QFileInfo(path).suffix().compare(QStringLiteral("dwg"), Qt::CaseInsensitive) == 0;
}

// A .3dm model's bodies and blocks, by import_3dm.
bool isThreeDmFile(const QString& path) {
  return QFileInfo(path).suffix().compare(QStringLiteral("3dm"), Qt::CaseInsensitive) == 0;
}

// A .sldasm assembly (mitcad#2929): its referenced files listed and asked
// for as an .iam's are.
bool isSldasmFile(const QString& path) {
  return QFileInfo(path).suffix().compare(QStringLiteral("sldasm"), Qt::CaseInsensitive) == 0;
}

// A .sldprt part or a .sldasm assembly, by import_sldprt (mitcad#2929).
bool isSldprtFile(const QString& path) {
  return isSldasmFile(path) ||
         QFileInfo(path).suffix().compare(QStringLiteral("sldprt"), Qt::CaseInsensitive) == 0;
}

// An XT file, text (.x_t) or binary (.x_b), by import_xt (mitcad#5979):
// its bodies, or its assembly's parts as components.
bool isXtFile(const QString& path) {
  const QString suffix = QFileInfo(path).suffix().toLower();
  return suffix == QLatin1String("x_t") || suffix == QLatin1String("x_b");
}

// An .asm assembly (mitcad#6766): its linked files listed and asked for as
// an .iam's are.
bool isAsmFile(const QString& path) {
  return QFileInfo(path).suffix().compare(QStringLiteral("asm"), Qt::CaseInsensitive) == 0;
}

// A .par or .psm component or an .asm assembly, by import_par (mitcad#6766).
bool isParFile(const QString& path) { return fileKind(path) == FileKind::Par; }

// The worker's exit status. While import threads that the hang watchdog
// gave up still run (their geometry kernel call has not returned), the
// worker ends here, without the static destructors that would tear down
// OCCT's state under them and crash the worker after it wrote its result
// (mitcad#82).
int endWorker(int code) {
  if (abandoned_imports() > 0) {
    std::fflush(nullptr);
    std::_Exit(code);
  }
  return code;
}

// A listing before the import (mitcad#922): the documents an .f3d design
// refers to (`links` false) or a building project's linked models, with
// the options of `optionsFile` (the documents' files chosen so far),
// written as JSON to `resultFile`. A reader's fault ends this process; the
// application reports it as the import process stopping.
int runListing(const QByteArray& path, bool links, const QString& optionsFile, const QString& resultFile) {
  QJsonObject options;
  if (!optionsFile.isEmpty()) {
    QFile file(optionsFile);
    if (file.open(QIODevice::ReadOnly)) {
      options = QJsonDocument::fromJson(file.readAll()).object();
    }
  }
  // An .iam assembly's referenced files and how each is found (mitcad#2658),
  // or a .sldasm (mitcad#2929) or an .asm one's (mitcad#6766).
  const bool sldasm = !links && isSldasmFile(QString::fromUtf8(path));
  const bool parAssembly = !links && isAsmFile(QString::fromUtf8(path));
  const bool iam = !links && (isIamFile(QString::fromUtf8(path)) || sldasm || parAssembly);
  options.insert(links ? QStringLiteral("list_links")
                 : iam ? QStringLiteral("list_files")
                       : QStringLiteral("list_references"),
                 true);
  QJsonObject listed;
  try {
    rust::Box<Document> document = new_document();
    listed = links    ? parseObject(document->import_rvt(rustStr(path), rustStr(compactJson(options))))
             : sldasm ? parseObject(document->import_sldprt(rustStr(path), rustStr(compactJson(options))))
             : parAssembly ? parseObject(document->import_par(rustStr(path), rustStr(compactJson(options))))
             : iam    ? parseObject(document->import_iam(rustStr(path), rustStr(compactJson(options))))
                   : parseObject(document->import_f3d_timeline(rustStr(path), rustStr(compactJson(options))));
  } catch (const std::exception& e) {
    std::fprintf(stderr, "import-failed %s\n", e.what());
    return endWorker(3);
  }
  if (!writeFile(resultFile, QJsonDocument(listed).toJson(QJsonDocument::Compact))) {
    std::fprintf(stderr, "import-failed cannot write the listing\n");
    return endWorker(3);
  }
  std::printf("import-listed\n");
  std::fflush(stdout);
  return endWorker(0);
}

} // namespace

int runImportWorker(int argc, char* argv[]) {
  QCoreApplication app(argc, argv);
  QCommandLineParser parser;
  const QCommandLineOption worker(QStringLiteral("import-worker"),
                                  QStringLiteral(".f3d, .f3z, .FCStd, .ipt, .iam, .ifc, .ifczip, .rvt, .rfa, "
                                                 ".sc, .solidcraft, .dwg, .3dm, .sldprt, .sldasm, .x_t, .x_b, "
                                                 ".par, .psm or .asm file"),
                                  QStringLiteral("file"));
  const QCommandLineOption output(QStringLiteral("output"), QStringLiteral("Design file to write"),
                                  QStringLiteral("file"));
  const QCommandLineOption result(QStringLiteral("result"), QStringLiteral("Result (JSON) to write"),
                                  QStringLiteral("file"));
  // The result store (P7d): the design's costly results go there, so that
  // the application does not compute them again when it reads the design.
  const QCommandLineOption store(QStringLiteral("result-store"), QStringLiteral("Result store folder"),
                                 QStringLiteral("folder"));
  const QCommandLineOption minMs(QStringLiteral("persist-min-ms"), QStringLiteral("Milliseconds"),
                                 QStringLiteral("ms"));
  // The import's evaluation handed over (mitcad#413): every result a
  // store takes, however quick, goes to this store of the import's own,
  // which the application reads the design with.
  const QCommandLineOption handOff(QStringLiteral("hand-off-store"), QStringLiteral("Hand-off store folder"),
                                   QStringLiteral("folder"));
  // More options of the import (JSON): the files of the documents the
  // design refers to that the user chose (mitcad#196).
  const QCommandLineOption more(QStringLiteral("import-options"), QStringLiteral("Import options (JSON)"),
                                QStringLiteral("file"));
  // Only a listing before the import (mitcad#922): an .f3d design's
  // references or a building project's linked models, to --result.
  const QCommandLineOption listReferences(QStringLiteral("list-references"),
                                          QStringLiteral("List the documents the design refers to"));
  const QCommandLineOption listLinks(QStringLiteral("list-links"),
                                     QStringLiteral("List the building project's linked models"));
  parser.addOptions({worker, output, result, store, minMs, handOff, more, listReferences, listLinks});
  parser.process(app);
  const QByteArray path = parser.value(worker).toUtf8();
  if (parser.isSet(listReferences) || parser.isSet(listLinks)) {
    return runListing(path, parser.isSet(listLinks), parser.isSet(more) ? parser.value(more) : QString(),
                      parser.value(result));
  }

  rust::Box<Document> document = new_document();
  // Stop (T1e): import_f3d takes the cancel of the document's job as a
  // request to stop early. For tests, the job's delay slows down the
  // definitions it tries (MITCAD_TEST_RECOMPUTE_DELAY_MS=import_f3d=<ms>),
  // or each item of a drawing (import_dwg=<ms>, mitcad#589).
  const auto control = std::make_shared<rust::Box<JobControl>>(new_job_control());
  if (const int delay = testRecomputeDelay(isDwgFile(QString::fromUtf8(path)) ? QStringLiteral("import_dwg")
                                                                                : QStringLiteral("import_f3d"));
      delay > 0) {
    (*control)->set_test_delay(static_cast<std::uint32_t>(delay));
  }
  std::thread([control] { readRequests(control); }).detach();
  // A FreeCAD document: its structure, sketches and history in one
  // command, which has no stop yet (and no item count for the progress);
  // an .ipt part's bodies likewise.
  const bool freecad = isFreeCadFile(QString::fromUtf8(path));
  const bool ipt = isIptFile(QString::fromUtf8(path));
  // An IFC file: its building model in one command (mitcad#273).
  const bool ifc = isIfcFile(QString::fromUtf8(path));
  // A building project's elements likewise (mitcad#274).
  const bool rvt = isRvtFile(QString::fromUtf8(path));
  // A SolidCraft design: its history in one command (mitcad#450).
  const bool solidcraft = isSolidcraftFile(QString::fromUtf8(path));
  // A drawing's 3D content likewise (mitcad#453).
  const bool dwg = isDwgFile(QString::fromUtf8(path));
  // A .3dm model's bodies likewise.
  const bool threeDm = isThreeDmFile(QString::fromUtf8(path));
  // A .sldprt part's bodies or a .sldasm assembly's components likewise
  // (mitcad#2929).
  const bool sldprt = isSldprtFile(QString::fromUtf8(path));
  // An XT file's bodies or assembly likewise (mitcad#5979).
  const bool xt = isXtFile(QString::fromUtf8(path));
  // A .par or .psm component's bodies or an .asm assembly's components
  // likewise (mitcad#6766).
  const bool par = isParFile(QString::fromUtf8(path));
  QJsonObject moreOptions;
  if (parser.isSet(more)) {
    QFile file(parser.value(more));
    if (file.open(QIODevice::ReadOnly)) {
      moreOptions = QJsonDocument::fromJson(file.readAll()).object();
    }
  }
  // For tests: an .f3d design's timeline from a dump (import_f3d's `dump`)
  // instead of its own streams, as a synthetic design has none
  // (tools/ui-import-deviations-test.sh, mitcad#379).
  const QString testDump = qEnvironmentVariable("MITCAD_TEST_IMPORT_DUMP");
  // The timeline's length, for the progress dialog: the items the import
  // replays, the design's and those of each document it refers to that it
  // imports, once each (mitcad#2635; import_f3d's `count_items` with the
  // import's own options), not the largest design's of a package.
  try {
    if (!freecad && !ipt && !ifc && !rvt && !solidcraft && !dwg && !threeDm && !sldprt && !xt && !par) {
      QJsonObject count = moreOptions;
      count.insert(QStringLiteral("count_items"), true);
      if (!testDump.isEmpty()) {
        count.insert(QStringLiteral("dump"), testDump);
      }
      const QJsonObject counted =
          parseObject(document->import_f3d_timeline(rustStr(path), rustStr(compactJson(count))));
      std::printf("import-items %d\n", counted.value(QStringLiteral("items")).toInt());
      std::fflush(stdout);
    }
  } catch (const std::exception&) {
    // The import itself says what is wrong with the file.
  }
  QJsonObject command =
      freecad ? QJsonObject{{QStringLiteral("cmd"), QStringLiteral("import_fcstd")},
                            {QStringLiteral("path"), QString::fromUtf8(path)},
                            {QStringLiteral("bodies_only"), false}}
      : ifc   ? QJsonObject{{QStringLiteral("cmd"), QStringLiteral("import_ifc")},
                            {QStringLiteral("path"), QString::fromUtf8(path)}}
      : rvt   ? QJsonObject{{QStringLiteral("cmd"), QStringLiteral("import_rvt")},
                            {QStringLiteral("path"), QString::fromUtf8(path)}}
      : solidcraft
          ? QJsonObject{{QStringLiteral("cmd"), QStringLiteral("import_solidcraft")},
                        {QStringLiteral("path"), QString::fromUtf8(path)}}
      : dwg   ? QJsonObject{{QStringLiteral("cmd"), QStringLiteral("import_dwg")},
                            {QStringLiteral("path"), QString::fromUtf8(path)}}
      : threeDm
          ? QJsonObject{{QStringLiteral("cmd"), QStringLiteral("import_3dm")},
                        {QStringLiteral("path"), QString::fromUtf8(path)}}
      : sldprt
          ? QJsonObject{{QStringLiteral("cmd"), QStringLiteral("import_sldprt")},
                        {QStringLiteral("path"), QString::fromUtf8(path)}}
      : xt    ? QJsonObject{{QStringLiteral("cmd"), QStringLiteral("import_xt")},
                            {QStringLiteral("path"), QString::fromUtf8(path)}}
      : par   ? QJsonObject{{QStringLiteral("cmd"), QStringLiteral("import_par")},
                            {QStringLiteral("path"), QString::fromUtf8(path)}}
      : ipt   ? QJsonObject{{QStringLiteral("cmd"), QStringLiteral("import_ipt")},
                            {QStringLiteral("path"), QString::fromUtf8(path)},
                            {QStringLiteral("hang_limit"), kHangLimit}}
              : QJsonObject{{QStringLiteral("cmd"), QStringLiteral("import_f3d")},
                            {QStringLiteral("path"), QString::fromUtf8(path)},
                            {QStringLiteral("hang_limit"), kHangLimit},
                            // An item's definitions evaluated in parallel
                            // (mitcad#95): the logical cores, at most 8.
                            {QStringLiteral("threads"), importThreads()}};
  // (A building project's: the linked models' files chosen, mitcad#275.)
  if (!freecad && !ipt && !ifc && !solidcraft && !dwg && !threeDm && !sldprt && !xt && !par) {
    for (auto it = moreOptions.begin(); it != moreOptions.end(); ++it) {
      command.insert(it.key(), it.value());
    }
  }
  // An .iam assembly's parts with their design history or their stored
  // bodies only (mitcad#507).
  if (isIamFile(QString::fromUtf8(path)) && moreOptions.contains(QStringLiteral("history"))) {
    command.insert(QStringLiteral("history"), moreOptions.value(QStringLiteral("history")).toBool());
  }
  // Preserve parametric history (mitcad#7372; an .f3d design's is in the
  // options above).
  if ((freecad || ipt || solidcraft || sldprt) && moreOptions.value(QStringLiteral("preserve_history")).toBool()) {
    command.insert(QStringLiteral("preserve_history"), true);
  }
  // Its folders searched and files chosen for missing files (mitcad#2658),
  // a .sldasm's (mitcad#2929) and an .asm's (mitcad#6766) too.
  if (isIamFile(QString::fromUtf8(path)) || isSldasmFile(QString::fromUtf8(path)) ||
      isAsmFile(QString::fromUtf8(path))) {
    for (const QString& key : {QStringLiteral("search_paths"), QStringLiteral("files")}) {
      if (moreOptions.contains(key)) {
        command.insert(key, moreOptions.value(key));
      }
    }
  }
  // (For tests, the dump above.)
  if (!testDump.isEmpty() && !freecad && !ipt && !ifc && !rvt && !solidcraft && !dwg && !threeDm && !sldprt &&
      !xt && !par) {
    command.insert(QStringLiteral("dump"), testDump);
  }
  QJsonObject answer;
  // The import's time by its parts, for the application's log (mitcad#6084).
  QElapsedTimer clock;
  clock.start();
  document->attach_job(**control);
  const auto relayed = std::make_shared<std::atomic<bool>>(false);
  std::thread questions([control, relayed] { relayQuestions(control, relayed); });
  const auto endQuestions = [&questions, &relayed] {
    relayed->store(true);
    if (questions.joinable()) {
      questions.join();
    }
  };
  // A drawing whose 3D content does not read may still have 2D content.
  QString failed3d;
  try {
    answer = parseObject(document->command(rustStr(compactJson(command))));
  } catch (const std::exception& e) {
    if (!dwg) {
      endQuestions();
      std::fprintf(stderr, "import-failed %s\n", e.what());
      return endWorker(3);
    }
    failed3d = QString::fromUtf8(e.what());
  }
  endQuestions();
  // A stop from now on has nothing to stop.
  document->detach_job();
  // A drawing's 2D content (mitcad#4752): a drawing of the design whose
  // model space holds it, its layouts sheets, beside the 3D content (none
  // added for a drawing without 2D content). Its answer goes with the
  // import's as `drawing_2d`; its notes join the import's warnings.
  if (dwg) {
    QJsonObject drawing;
    QJsonObject command2d{{QStringLiteral("cmd"), QStringLiteral("drafting_import_dwg")},
                          {QStringLiteral("path"), QString::fromUtf8(path)},
                          {QStringLiteral("only_with_2d"), true}};
    // A damaged drawing read with Recover (mitcad#5229): as far as it can
    // be read, then audited.
    if (moreOptions.value(QStringLiteral("recover")).toBool()) {
      command2d.insert(QStringLiteral("recover"), true);
    }
    try {
      drawing = parseObject(document->command(rustStr(compactJson(command2d))));
    } catch (const std::exception& e) {
      if (!failed3d.isEmpty()) {
        std::fprintf(stderr, "import-failed %s\n", failed3d.toUtf8().constData());
        return endWorker(3);
      }
      QJsonArray warnings = answer.value(QStringLiteral("warnings")).toArray();
      warnings.append(
          QObject::tr("The drawing's 2D content could not be read: %1").arg(QString::fromUtf8(e.what())));
      answer.insert(QStringLiteral("warnings"), warnings);
    }
    const QJsonValue added = drawing.value(QStringLiteral("drawing"));
    if (!added.isNull() && !added.isUndefined()) {
      QJsonArray warnings = answer.value(QStringLiteral("warnings")).toArray();
      if (!failed3d.isEmpty()) {
        warnings.append(QObject::tr("The drawing's 3D content could not be read: %1").arg(failed3d));
      }
      for (const QJsonValue& note : drawing.value(QStringLiteral("notes")).toArray()) {
        warnings.append(note);
      }
      answer.insert(QStringLiteral("warnings"), warnings);
      answer.insert(QStringLiteral("drawing_2d"), drawing);
    } else if (!failed3d.isEmpty()) {
      std::fprintf(stderr, "import-failed %s\n", failed3d.toUtf8().constData());
      return endWorker(3);
    }
  }
  const QByteArray label = QFileInfo(QString::fromUtf8(path)).fileName().toUtf8();
  const qint64 imported = clock.restart();
  const QByteArray build = resultStoreBuildId().toUtf8();
  if (parser.isSet(store)) {
    const QByteArray folder = parser.value(store).toUtf8();
    document->set_result_store(rustStr(folder), rustStr(build), rustStr(label));
  }
  if (parser.isSet(handOff)) {
    // Both stores at once: each result is read and compressed once, on
    // several threads (mitcad#6084: a building project has 13,000).
    const QByteArray folder = parser.value(handOff).toUtf8();
    const QJsonObject written = parseObject(document->hand_off_and_persist(
        rustStr(folder), rustStr(build), rustStr(label), parser.value(minMs).toDouble()));
    const auto results = [&written](const QString& where) {
      return written.value(where).toObject().value(QStringLiteral("results")).toInt();
    };
    std::printf("import-handed-over %d\n", results(QStringLiteral("handed")));
    if (parser.isSet(store)) {
      std::printf("import-stored %d\n", results(QStringLiteral("stored")));
    }
    std::fflush(stdout);
  } else if (parser.isSet(store)) {
    const QJsonObject persisted = parseObject(document->persist_results(parser.value(minMs).toDouble()));
    std::printf("import-stored %d\n", persisted.value(QStringLiteral("results")).toInt());
    std::fflush(stdout);
  }
  const qint64 stored = clock.restart();
  const rust::String design = document->to_json();
  if (!writeFile(parser.value(output), QByteArray(design.data(), static_cast<qsizetype>(design.size()))) ||
      !writeFile(parser.value(result), QJsonDocument(answer).toJson(QJsonDocument::Compact))) {
    std::fprintf(stderr, "import-failed cannot write the result\n");
    return endWorker(3);
  }
  // (The steps of an import that times them: a building project's.)
  QStringList steps;
  const QJsonObject times = answer.value(QStringLiteral("report"))
                                .toObject()
                                .value(QStringLiteral("import"))
                                .toObject()
                                .value(QStringLiteral("times"))
                                .toObject();
  for (auto it = times.begin(); it != times.end(); ++it) {
    steps << QStringLiteral("%1 %2").arg(it.key()).arg(it.value().toDouble() * 1000.0, 0, 'f', 0);
  }
  std::printf("import-times import %lld ms%s, results written %lld ms, design written %lld ms\n",
              static_cast<long long>(imported),
              steps.isEmpty() ? "" : qPrintable(QStringLiteral(" (%1)").arg(steps.join(QStringLiteral(", ")))),
              static_cast<long long>(stored), static_cast<long long>(clock.elapsed()));
  std::printf("import-done\n");
  std::fflush(stdout);
  return endWorker(0);
}

// ---------------------------------------------------------------------------
// The application's side

F3dImport::F3dImport(const QString& path, QWidget* window)
    : QObject(window), m_path(path), m_window(window) {}

F3dImport::~F3dImport() {
  if (m_process != nullptr && m_process->state() != QProcess::NotRunning) {
    m_process->kill();
    m_process->waitForFinished(2000);
  }
  delete m_dialog;
}

void F3dImport::start() {
  if (!m_dir.isValid()) {
    done(false, tr("No temporary directory for the import."));
    return;
  }
  const QString name = QFileInfo(m_path).fileName();
  // (A batch's next file shows its progress in the dialog of the one
  // before, adoptProgress.)
  if (m_dialog == nullptr) {
    m_dialog = new ImportProgress(
        m_window, [this] { stop(); }, [this] { cancel(); });
  }
  m_ticker = new QTimer(this);
  m_ticker->setInterval(500);
  connect(m_ticker, &QTimer::timeout, this, &F3dImport::tick);
  m_clock.start();
  m_ticker->start();
  // A listing's time limit (kListLimit): its process is ended, and the
  // import goes on without it (listingFinished).
  m_listWatch = new QTimer(this);
  m_listWatch->setSingleShot(true);
  connect(m_listWatch, &QTimer::timeout, this, [this] {
    if (m_finished || m_process == nullptr ||
        (m_phase != Phase::ListingReferences && m_phase != Phase::ListingLinks &&
         m_phase != Phase::ListingFiles)) {
      return;
    }
    m_listTimedOut = true;
    m_process->kill();
  });

  // What becomes of the features that do not rebuild (mitcad#7372): asked
  // by File > Open and Import, before anything of the file is read.
  if (!m_preset && m_ask && !m_preserveHistory && importAsksHistoryChoice(m_path)) {
    const QPointer<F3dImport> self(this);
    const std::optional<bool> preserve = askImportHistory(m_window, m_path, m_batchCount);
    if (self == nullptr || m_finished) {
      return;
    }
    if (!preserve) {
      done(false, QString());
      return;
    }
    m_preserveHistory = preserve;
  }

  if (m_preset) {
    // (Run again with the options of the import before, mitcad#379.)
  } else if (!isFreeCadFile(m_path) && !isIptFile(m_path) && !isIfcFile(m_path) && !isRvtFile(m_path) &&
             !isSolidcraftFile(m_path) && !isDwgFile(m_path) && !isThreeDmFile(m_path) && !isSldprtFile(m_path) &&
             !isXtFile(m_path) && !isParFile(m_path)) {
    // The documents it refers to, listed by the worker (mitcad#922); the
    // import starts once they are asked for (finishReferences).
    m_folder = QFileInfo(m_path).absolutePath();
    listReferences();
    return;
  } else if (isRvtFile(m_path)) {
    // Its linked models likewise (linksListed).
    m_folder = QFileInfo(m_path).absolutePath();
    listLinks();
    return;
  } else if (isIamFile(m_path)) {
    // Parts with their design history (mitcad#507): asked by File > Open
    // and Import, else as chosen last.
    bool history = iamPartsHistory(QSettings());
    if (m_ask) {
      const std::optional<IamImportChoice> chosen = askIamImport(m_window, m_path, m_preserveHistory.value_or(false));
      if (!chosen) {
        done(false, QString());
        return;
      }
      history = chosen->history;
      // (The stored bodies only: nothing said for a batch's other files.)
      if (history) {
        m_preserveHistory = chosen->preserveHistory;
      } else {
        m_preserveHistory.reset();
      }
    }
    m_options.insert(QStringLiteral("history"), history);
    qInfo().noquote() << QStringLiteral("Import of %1: parts with their design history %2")
                             .arg(logname::file(name), history ? QStringLiteral("on") : QStringLiteral("off"));
    // The folders searched for missing files before (mitcad#2658), after
    // the assembly's own folder tree; asked (File > Open and Import), the
    // files still missing go to the Missing Files dialog first.
    const QStringList folders = iamSearchFolders(QSettings());
    if (!folders.isEmpty()) {
      m_options.insert(QStringLiteral("search_paths"), QJsonArray::fromStringList(folders));
      qInfo().noquote() << QStringLiteral("Import of %1: %2 remembered search folders").arg(logname::file(name))
                               .arg(folders.size());
    }
    if (m_ask) {
      m_folder = QFileInfo(m_path).absolutePath();
      listIamFiles();
      return;
    }
  } else if (isSldasmFile(m_path) || isAsmFile(m_path)) {
    // A .sldasm assembly's missing files as an .iam's (mitcad#2929), an
    // .asm's too (mitcad#6766): the remembered folders searched, the files
    // still missing asked first.
    const QStringList folders = iamSearchFolders(QSettings());
    if (!folders.isEmpty()) {
      m_options.insert(QStringLiteral("search_paths"), QJsonArray::fromStringList(folders));
    }
    if (m_ask) {
      m_folder = QFileInfo(m_path).absolutePath();
      listIamFiles();
      return;
    }
  }
  startImport();
}

void F3dImport::startWorker(const QStringList& arguments) {
  m_errors.clear();
  m_output.clear();
  m_lastLine.clear();
  m_failure.clear();
  m_process = new QProcess(this);
  QProcessEnvironment environment = QProcessEnvironment::systemEnvironment();
  // The importer's trace gives a line per timeline item: the progress.
  environment.insert(QStringLiteral("MITCAD_IMPORT_TRACE"), QStringLiteral("1"));
  m_process->setProcessEnvironment(environment);
  connect(m_process, &QProcess::readyReadStandardOutput, this, &F3dImport::readProgress);
  connect(m_process, &QProcess::readyReadStandardError, this, &F3dImport::readProgress);
  QProcess* const process = m_process;
  connect(m_process, &QProcess::finished, this, [this, process](int exitCode, QProcess::ExitStatus status) {
    if (process == m_process) {
      processFinished(exitCode, status);
    }
  });
  connect(m_process, &QProcess::errorOccurred, this, [this, process](QProcess::ProcessError error) {
    if (error == QProcess::FailedToStart && process == m_process) {
      done(false, tr("The import could not start: %1").arg(m_process->errorString()));
    }
  });
  tick();
  if (!m_dialog->isVisible()) {
    showDialog(m_dialog);
  }
  m_process->start(QCoreApplication::applicationFilePath(), arguments);
}

bool F3dImport::preservesHistory() const {
  return m_options.value(QStringLiteral("preserve_history")).toBool();
}

void F3dImport::startImport() {
  m_phase = Phase::Importing;
  m_listing.clear();
  if (!m_preset && m_preserveHistory.value_or(false)) {
    m_options.insert(QStringLiteral("preserve_history"), true);
  }
  if (preservesHistory()) {
    qInfo().noquote() << QStringLiteral("Import of %1: %2").arg(logname::file(QFileInfo(m_path).fileName()),
                                                                importHistoryChoiceName(true));
  }
  m_dialog->setStoppable(!isFreeCadFile(m_path) && !isIptFile(m_path) && !isIfcFile(m_path) &&
                         !isRvtFile(m_path) && !isSolidcraftFile(m_path) && !isDwgFile(m_path) &&
                         !isThreeDmFile(m_path) && !isSldprtFile(m_path) && !isXtFile(m_path) &&
                         !isParFile(m_path));
  qInfo().noquote() << QStringLiteral("Import of %1 started").arg(logname::file(QFileInfo(m_path).fileName()));
  QStringList arguments{QStringLiteral("--import-worker"), m_path, QStringLiteral("--output"),
                        m_dir.filePath(QStringLiteral("import.mitcad")), QStringLiteral("--result"),
                        m_dir.filePath(QStringLiteral("result.json"))};
  // The import's evaluation comes back in a store of its own (mitcad#413),
  // whether the user's store is on or not.
  arguments << QStringLiteral("--hand-off-store") << m_dir.filePath(QStringLiteral("results"));
  // The worker has no application name for the user's folders: it is
  // told where the result store is (P7d).
  if (const QString store = resultStoreDirectory(); !store.isEmpty()) {
    arguments << QStringLiteral("--result-store") << store << QStringLiteral("--persist-min-ms")
              << QString::number(resultStoreMinMs());
  }
  if (!m_options.isEmpty()) {
    const QString options = m_dir.filePath(QStringLiteral("options.json"));
    if (writeFile(options, QJsonDocument(m_options).toJson(QJsonDocument::Compact))) {
      arguments << QStringLiteral("--import-options") << options;
    }
  }
  startWorker(arguments);
}

QDialog* F3dImport::takeProgress() {
  ImportProgress* dialog = m_dialog;
  m_dialog = nullptr;
  if (dialog != nullptr) {
    dialog->setActions({}, {});
  }
  return dialog;
}

void F3dImport::adoptProgress(QDialog* dialog) {
  if (dialog == nullptr) {
    return;
  }
  delete m_dialog;
  // (Only an import's progress dialog is given, takeProgress.)
  m_dialog = static_cast<ImportProgress*>(dialog);
  m_dialog->setActions([this] { stop(); }, [this] { cancel(); });
}

void F3dImport::setOptions(const QJsonObject& options) {
  m_options = options;
  m_preset = true;
}

void F3dImport::listReferences() {
  const QString design = QFileInfo(m_path).fileName();
  m_phase = Phase::ListingReferences;
  m_listing = tr("Reading the documents %1 refers to").arg(design);
  qInfo().noquote() << QStringLiteral("Import references of %1: listed in the import process")
                           .arg(logname::file(design));
  QStringList arguments{QStringLiteral("--import-worker"), m_path, QStringLiteral("--list-references"),
                        QStringLiteral("--result"), m_dir.filePath(QStringLiteral("listing.json"))};
  if (!m_referenceFiles.isEmpty()) {
    QJsonObject options;
    options.insert(QStringLiteral("reference_files"), m_referenceFiles);
    const QString file = m_dir.filePath(QStringLiteral("listing-options.json"));
    if (writeFile(file, QJsonDocument(options).toJson(QJsonDocument::Compact))) {
      arguments << QStringLiteral("--import-options") << file;
    }
  }
  m_dialog->setStoppable(false);
  m_listTimedOut = false;
  startWorker(arguments);
  m_listWatch->start(kListLimit * 1000);
}

void F3dImport::listLinks() {
  const QString project = QFileInfo(m_path).fileName();
  m_phase = Phase::ListingLinks;
  m_listing = tr("Reading the linked models of %1").arg(project);
  qInfo().noquote() << QStringLiteral("Import links of %1: listed in the import process").arg(logname::file(project));
  // Listed once (mitcad#413: each listing reads the project): a link is
  // found by its own name, so a file chosen for one finds no other.
  m_dialog->setStoppable(false);
  m_listTimedOut = false;
  QStringList arguments{QStringLiteral("--import-worker"), m_path, QStringLiteral("--list-links"),
                        QStringLiteral("--result"), m_dir.filePath(QStringLiteral("listing.json"))};
  startWorker(arguments);
  m_listWatch->start(kListLimit * 1000);
}

void F3dImport::listingFinished(int exitCode, QProcess::ExitStatus status) {
  m_listWatch->stop();
  const bool references = m_phase == Phase::ListingReferences;
  const bool iamFiles = m_phase == Phase::ListingFiles;
  const QString name = QFileInfo(m_path).fileName();
  const QString what = references ? QStringLiteral("references")
                       : iamFiles ? QStringLiteral("files")
                                  : QStringLiteral("links");
  // (This process is done: the next one, a listing or the import, is new.)
  QProcess* const process = m_process;
  m_process = nullptr;
  process->deleteLater();
  QString notListed;
  if (m_listTimedOut) {
    notListed = QStringLiteral("no answer in %1 s").arg(kListLimit);
  } else if (status != QProcess::NormalExit || (exitCode != 0 && m_failure.isEmpty())) {
    // A reader's fault on the file (a crash, a panic, memory): the import
    // would meet it again.
    qWarning().noquote() << QStringLiteral("Import %1 of %2: the import process stopped")
                                .arg(what, logname::file(name));
    done(false, failure(exitCode, status));
    return;
  } else if (exitCode != 0) {
    // The import itself says what is wrong with the file.
    notListed = m_failure;
  }
  QJsonObject listed;
  if (notListed.isEmpty()) {
    QFile file(m_dir.filePath(QStringLiteral("listing.json")));
    if (file.open(QIODevice::ReadOnly)) {
      listed = QJsonDocument::fromJson(file.readAll()).object();
    } else {
      notListed = QStringLiteral("no listing written");
    }
  }
  if (!notListed.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Import %1 of %2 not listed: %3")
                             .arg(what, logname::file(name), logname::text(notListed));
    if (references) {
      finishReferences();
    } else {
      startImport();
    }
    return;
  }
  if (references) {
    referencesListed(listed);
  } else if (iamFiles) {
    iamFilesListed(listed);
  } else {
    linksListed(listed);
  }
}

void F3dImport::listIamFiles() {
  const QString assembly = QFileInfo(m_path).fileName();
  m_phase = Phase::ListingFiles;
  m_listing = tr("Reading the files %1 refers to").arg(assembly);
  qInfo().noquote() << QStringLiteral("Import files of %1: listed in the import process")
                           .arg(logname::file(assembly));
  QStringList arguments{QStringLiteral("--import-worker"), m_path, QStringLiteral("--list-references"),
                        QStringLiteral("--result"), m_dir.filePath(QStringLiteral("listing.json"))};
  // The folders and files chosen so far find what they can.
  QJsonObject options;
  for (const QString& key : {QStringLiteral("search_paths"), QStringLiteral("files")}) {
    if (m_options.contains(key)) {
      options.insert(key, m_options.value(key));
    }
  }
  const QString file = m_dir.filePath(QStringLiteral("listing-options.json"));
  if (writeFile(file, QJsonDocument(options).toJson(QJsonDocument::Compact))) {
    arguments << QStringLiteral("--import-options") << file;
  }
  m_dialog->setStoppable(false);
  m_listTimedOut = false;
  startWorker(arguments);
  m_listWatch->start(kListLimit * 1000);
}

void F3dImport::iamFilesListed(const QJsonObject& listed) {
  const QString assembly = QFileInfo(m_path).fileName();
  QVector<IamMissingFile> missing;
  for (const IamMissingFile& file : iamMissingFiles(listed)) {
    if (!m_iamAsked.contains(file.saved)) {
      missing.append(file);
    }
  }
  if (missing.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Missing Files: none to ask in %1 (%2 files listed)")
                             .arg(logname::file(assembly))
                             .arg(listed.value(QStringLiteral("files")).toArray().size());
    startImport();
    return;
  }
  // (The progress dialog comes back with the next process.)
  m_dialog->hide();
  const QPointer<F3dImport> self(this);
  const std::optional<MissingFilesChoice> choice = askMissingFiles(m_window, assembly, missing, m_folder);
  if (self == nullptr || m_finished) {
    return;
  }
  if (!choice) {
    done(false, QString());
    return;
  }
  for (const IamMissingFile& file : std::as_const(missing)) {
    m_iamAsked.append(file.saved);
  }
  // The files chosen join those chosen before; the folders searched come
  // first, then those searched before.
  QJsonObject files = m_options.value(QStringLiteral("files")).toObject();
  for (auto it = choice->files.begin(); it != choice->files.end(); ++it) {
    files.insert(it.key(), it.value());
  }
  if (!files.isEmpty()) {
    m_options.insert(QStringLiteral("files"), files);
  }
  QStringList folders = choice->searchFolders;
  for (const QJsonValue& value : m_options.value(QStringLiteral("search_paths")).toArray()) {
    if (!folders.contains(value.toString())) {
      folders << value.toString();
    }
  }
  if (!folders.isEmpty()) {
    m_options.insert(QStringLiteral("search_paths"), QJsonArray::fromStringList(folders));
  }
  if (!choice->files.isEmpty()) {
    m_folder = QFileInfo(choice->files.begin().value().toString()).absolutePath();
  }
  // A sub-assembly found now has files of its own, which may be missing
  // too: listed again.
  if (choice->assemblyFound) {
    listIamFiles();
    return;
  }
  startImport();
}

void F3dImport::referencesListed(const QJsonObject& listed) {
  const QString design = QFileInfo(m_path).fileName();
  int found = 0;
  for (const QJsonValue& value : listed.value(QStringLiteral("documents")).toArray()) {
    if (value.toObject().value(QStringLiteral("file")).isString()) {
      ++found;
    }
  }
  // The first document not found and not asked yet; a skipped one changes
  // nothing the listing found, so the next comes from the same listing.
  for (;;) {
    QJsonObject missing;
    for (const QJsonValue& value : listed.value(QStringLiteral("documents")).toArray()) {
      const QJsonObject document = value.toObject();
      if (!document.value(QStringLiteral("file")).isString() &&
          !m_asked.contains(document.value(QStringLiteral("document")).toString())) {
        missing = document;
        break;
      }
    }
    if (missing.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Import references of %1: %2 found, %3 skipped")
                               .arg(logname::file(design))
                               .arg(found)
                               .arg(m_skipped.size());
      finishReferences();
      return;
    }
    const QString urn = missing.value(QStringLiteral("document")).toString();
    m_asked.append(urn);
    const QString name = missing.value(QStringLiteral("name")).toString();
    const int version = missing.value(QStringLiteral("version")).toInt();
    const QString what = name.isEmpty() ? tr("a Document %1 Refers To").arg(design) : name;
    const QString title = version > 0 ? tr("Find %1, Version %2").arg(what).arg(version) : tr("Find %1").arg(what);
    qInfo().noquote() << QStringLiteral("References dialog: %1 version %2 of %3")
                             .arg(name.isEmpty() ? QStringLiteral("?") : logname::file(name))
                             .arg(version)
                             .arg(logname::file(design));
    // (The progress dialog comes back with the next process.)
    m_dialog->hide();
    const QPointer<F3dImport> self(this);
    const QString file =
        dialogChooseFile(m_window, title, m_folder, tr("Designs (*.f3d *.f3z)"), tr("&Use"), tr("&Skip"));
    if (self == nullptr || m_finished) {
      return;
    }
    if (file.isEmpty()) {
      m_skipped.append(urn);
      qInfo().noquote() << QStringLiteral("References dialog: skipped");
      continue;
    }
    m_referenceFiles.insert(urn, file);
    m_folder = QFileInfo(file).absolutePath();
    qInfo().noquote() << QStringLiteral("References dialog: chose %1").arg(logname::file(QFileInfo(file).fileName()));
    // Listed again: the chosen file's folder may hold the others, and a
    // document found refers to its own.
    listReferences();
    return;
  }
}

void F3dImport::finishReferences() {
  m_options = QJsonObject();
  if (!m_referenceFiles.isEmpty()) {
    m_options.insert(QStringLiteral("reference_files"), m_referenceFiles);
  }
  if (!m_skipped.isEmpty()) {
    m_options.insert(QStringLiteral("skipped_references"), m_skipped);
  }
  // The geometric tolerance of the Preferences (mitcad#224).
  m_options.insert(QStringLiteral("geometric_tolerance"), GeneralSettings::load().importTolerance);
  // Whether a retry on the file's stored bodies replaces imported bodies
  // that match them: asked when it comes to that (mitcad#283).
  m_options.insert(QStringLiteral("retry_bodies"), QStringLiteral("ask"));
  startImport();
}

void F3dImport::linksListed(const QJsonObject& listed) {
  QJsonObject files;
  const QString project = QFileInfo(m_path).fileName();
  QStringList asked;
  for (const QJsonValue& value : listed.value(QStringLiteral("links")).toArray()) {
    const QJsonObject link = value.toObject();
    const QString missing = link.value(QStringLiteral("file")).toString();
    if (link.value(QStringLiteral("found")).isString() || missing.isEmpty() || asked.contains(missing)) {
      continue;
    }
    asked.append(missing);
    qInfo().noquote() << QStringLiteral("Links dialog: %1 of %2").arg(logname::file(missing), logname::file(project));
    // (The progress dialog comes back with the import's process.)
    m_dialog->hide();
    const QPointer<F3dImport> self(this);
    const QString file = dialogChooseFile(m_window, tr("Find the Linked Model %1").arg(missing), m_folder,
                                          tr("Building projects (*.rvt)"), tr("&Use"), tr("&Skip"));
    if (self == nullptr || m_finished) {
      return;
    }
    if (file.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Links dialog: skipped");
      continue;
    }
    files.insert(missing, file);
    m_folder = QFileInfo(file).absolutePath();
    qInfo().noquote() << QStringLiteral("Links dialog: chose %1").arg(logname::file(QFileInfo(file).fileName()));
  }
  if (!files.isEmpty()) {
    m_options.insert(QStringLiteral("link_files"), files);
  }
  startImport();
}

void F3dImport::readProgress() {
  if (m_process == nullptr) {
    return;
  }
  // A read may end partway through a line. The worker sends questions
  // on stdout and traces on stderr, so each channel keeps its own line.
  m_errors += m_process->readAllStandardError();
  m_output += m_process->readAllStandardOutput();
  readProgressLines(m_errors);
  readProgressLines(m_output);
  tick();
}

void F3dImport::readProgressLines(QByteArray& pending) {
  const QString name = QFileInfo(m_path).fileName();
  qsizetype end = 0;
  while ((end = pending.indexOf('\n')) >= 0) {
    const QString line = QString::fromUtf8(pending.left(end)).trimmed();
    pending.remove(0, end + 1);
    // The timeline's count, its items started and done, and their
    // components (mitcad#2331).
    const ImportItemProgress::Line progress = m_progress.read(line);
    if (progress == ImportItemProgress::Line::Done) {
      qDebug().noquote() << QStringLiteral("Import item %1: %2").arg(m_progress.done()).arg(m_progress.lastDone());
    }
    if (progress != ImportItemProgress::Line::Other) {
      continue;
    }
    if (line.startsWith(QStringLiteral("import-handed-over "))) {
      m_handedOver = line.mid(19).toInt();
      qInfo().noquote() << QStringLiteral("Import handed over %1 results").arg(m_handedOver);
      continue;
    }
    if (line.startsWith(QStringLiteral("import-stored "))) {
      qInfo().noquote() << QStringLiteral("Import stored %1 results").arg(line.mid(14).toInt());
      continue;
    }
    // Where the import process's time went (mitcad#6084).
    if (line.startsWith(QStringLiteral("import-times "))) {
      qInfo().noquote() << QStringLiteral("Import times of %1: %2").arg(logname::file(name), line.mid(13));
      continue;
    }
    if (line.startsWith(QStringLiteral("import-ask "))) {
      // (Asked once back in the event loop, not inside this read.)
      const QString question = line.mid(11);
      QTimer::singleShot(0, this, [this, question] { askRetryBodies(question); });
      continue;
    }
    if (line == QStringLiteral("import-stopping")) {
      qInfo().noquote() << (preservesHistory()
                                ? QStringLiteral("Import of %1 stopping: the remaining items keep their places")
                                : QStringLiteral("Import of %1 stopping: the remaining items take the file's bodies"))
                               .arg(logname::file(name));
      continue;
    }
    // An .iam assembly's part (mitcad#507): its import started or done.
    if (const std::optional<IamPartProgress> part = parseIamPartProgress(line)) {
      m_parts = part->parts;
      m_part = part->part;
      m_partName = part->file;
      if (part->outcome.isEmpty()) {
        // A new part's timeline, if it has one.
        m_progress.startPart();
        qInfo().noquote()
            << QStringLiteral("Import of %1: part %2 of %3: %4").arg(logname::file(name)).arg(m_part).arg(m_parts)
                   .arg(logname::component(m_partName));
      } else {
        m_partsDone = std::max(m_partsDone, m_part);
        qInfo().noquote() << QStringLiteral("Import of %1: part %2 of %3: %4: %5 in %6 s")
                                 .arg(logname::file(name))
                                 .arg(m_part)
                                 .arg(m_parts)
                                 .arg(logname::component(m_partName), part->outcome)
                                 .arg(part->seconds, 0, 'f', 2);
      }
      continue;
    }
    if (line == QStringLiteral("import-listed")) {
      continue;
    }
    // Its tries and its peak memory with the phase it was in (mitcad#6684):
    // a report of an import that took much memory shows them.
    if (const QString note = importRunNote(line, name); !note.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Import run of %1: %2").arg(logname::file(name), note);
      continue;
    }
    if (line.startsWith(QStringLiteral("import-failed "))) {
      m_failure = line.mid(14);
      continue;
    }
    if (!line.startsWith(QStringLiteral("import:")) && !line.isEmpty()) {
      m_lastLine = line;
    }
  }
}

void F3dImport::askRetryBodies(const QString& question) {
  if (m_finished || m_process == nullptr || m_question != nullptr) {
    return;
  }
  const QString name = QFileInfo(m_path).fileName();
  qInfo().noquote() << QStringLiteral("Import of %1 asks: %2").arg(logname::file(name), question);
  // (On the heap, under the window: the import may end, and this object
  // go, while it asks.)
  QPointer<QMessageBox> box =
      new QMessageBox(QMessageBox::Question, tr("Keep the Imported Bodies?"), question, QMessageBox::NoButton,
                      m_window.data());
  box->setObjectName(QStringLiteral("importRetryBodies"));
  QPushButton* keep = box->addButton(tr("&Keep Imported Bodies"), QMessageBox::AcceptRole);
  keep->setToolTip(tr("The bodies imported as features stay"));
  QPushButton* replace = box->addButton(tr("&Replace with Stored Bodies"), QMessageBox::DestructiveRole);
  replace->setToolTip(tr("The file's stored bodies replace them, so that the item can build on those"));
  box->setDefaultButton(keep);
  box->setEscapeButton(keep);
  m_question = box;
  const QPointer<F3dImport> self(this);
  prepareModal(box);
  execDialog(box);
  if (box == nullptr) {
    return;
  }
  const bool replacing = box->clickedButton() == replace;
  box->deleteLater();
  if (self == nullptr || m_finished || m_process == nullptr) {
    return;
  }
  m_question = nullptr;
  m_process->write(replacing ? "answer replace\n" : "answer keep\n");
  qInfo().noquote() << QStringLiteral("Import of %1 answer: %2")
                           .arg(logname::file(name), replacing ? QStringLiteral("replace") : QStringLiteral("keep"));
}

void F3dImport::tick() {
  if (m_finished || m_dialog == nullptr) {
    return;
  }
  const qint64 seconds = m_clock.elapsed() / 1000;
  QString item;
  if (!m_listing.isEmpty()) {
    // A listing before the import (mitcad#922).
    item = m_listing;
  } else if (m_parts > 0) {
    // An .iam assembly's part being imported, and its timeline item when it
    // is replayed (mitcad#507).
    item = m_progress.partText(std::clamp(m_part, 1, m_parts), m_parts, m_partName);
  } else {
    // The items done so far plus one, never going back, and the item
    // being worked on by its name and component (mitcad#2331).
    item = m_progress.text();
  }
  // Each new number shown, for the tests (mitcad#2331).
  const int shown = m_parts > 0 ? std::clamp(m_part, 1, m_parts) : m_progress.items() > 0 ? m_progress.shown() : 0;
  if (shown > 0 && shown != m_shownNumber) {
    m_shownNumber = shown;
    qInfo().noquote() << QStringLiteral("Import progress: %1 %2 of %3")
                             .arg(m_parts > 0 ? QStringLiteral("component") : QStringLiteral("timeline item"))
                             .arg(shown)
                             .arg(m_parts > 0 ? m_parts : m_progress.items());
  }
  const QString time =
      !m_stopping ? tr("%1 s elapsed").arg(seconds)
      : preservesHistory()
          ? tr("Stopping: the remaining items keep their places in the timeline without a result (%1 s)").arg(seconds)
          : tr("Stopping: the remaining items come in as the file's bodies (%1 s)").arg(seconds);
  // A batch's file (mitcad#1894): which of how many.
  const QString file = m_batchCount > 1 ? tr("Importing %1 (file %2 of %3)")
                                              .arg(QFileInfo(m_path).fileName())
                                              .arg(m_batchIndex)
                                              .arg(m_batchCount)
                                        : tr("Importing %1").arg(QFileInfo(m_path).fileName());
  m_dialog->showProgress(file, item,
                         m_parts > 0 ? m_partsDone : m_progress.done(), m_parts > 0 ? m_parts : m_progress.items(),
                         time);
}

void F3dImport::stop() {
  if (m_finished || m_stopping || m_process == nullptr || m_phase != Phase::Importing) {
    return;
  }
  m_stopping = true;
  qInfo().noquote() << QStringLiteral("Import of %1: stop requested after %2 s")
                           .arg(logname::file(QFileInfo(m_path).fileName()))
                           .arg(m_clock.elapsed() / 1000);
  m_process->write("stop\n");
  m_dialog->setStopping();
  tick();
}

void F3dImport::cancel() {
  if (m_finished) {
    return;
  }
  qInfo().noquote() << QStringLiteral("Import of %1 cancelled").arg(logname::file(QFileInfo(m_path).fileName()));
  if (m_process != nullptr) {
    m_process->kill();
  }
  done(false, QString());
}

QString F3dImport::failure(int exitCode, QProcess::ExitStatus status) const {
  // The worker's own message: it ended as it meant to.
  if (status == QProcess::NormalExit && !m_failure.isEmpty()) {
    return m_failure;
  }
  // Otherwise it stopped (a crash, a panic of a reader, memory): said in
  // words with the item it was importing (mitcad#2085); its last raw line
  // goes to the log only, as does how the process ended.
  qWarning().noquote() << QStringLiteral("Import of %1: the import process ended: %2")
                              .arg(logname::file(QFileInfo(m_path).fileName()),
                                   workerEndText(exitCode, status == QProcess::CrashExit));
  if (!m_lastLine.isEmpty()) {
    qWarning().noquote() << QStringLiteral("Import of %1: the import process's last line: %2")
                                .arg(logname::file(QFileInfo(m_path).fileName()), logname::text(m_lastLine));
  }
  return importWorkerStopped(status == QProcess::CrashExit, exitCode, stoppedItem(), m_lastLine);
}

QString F3dImport::stoppedItem() const {
  if (m_parts > 0) {
    const QString part = m_partName.isEmpty() ? tr("component %1").arg(std::clamp(m_part, 1, m_parts))
                                              : tr("component %1").arg(m_partName);
    return m_progress.current().isEmpty() ? part
                                          : tr("timeline item %1 (%2) of %3")
                                                .arg(std::max(m_progress.position(), 1))
                                                .arg(m_progress.current(), part);
  }
  if (m_progress.position() > 0) {
    return m_progress.current().isEmpty()
               ? tr("timeline item %1").arg(m_progress.position())
               : tr("timeline item %1 (%2)").arg(m_progress.position()).arg(m_progress.current());
  }
  return QString();
}

void F3dImport::processFinished(int exitCode, QProcess::ExitStatus status) {
  if (m_finished) {
    return;
  }
  readProgress();
  if (m_phase == Phase::ListingReferences || m_phase == Phase::ListingLinks || m_phase == Phase::ListingFiles) {
    listingFinished(exitCode, status);
    return;
  }
  if (exitCode != 0 || status != QProcess::NormalExit) {
    done(false, failure(exitCode, status));
    return;
  }
  QFile design(m_dir.filePath(QStringLiteral("import.mitcad")));
  QFile result(m_dir.filePath(QStringLiteral("result.json")));
  if (!design.open(QIODevice::ReadOnly) || !result.open(QIODevice::ReadOnly)) {
    done(false, tr("The import wrote no result."));
    return;
  }
  const QByteArray project = design.readAll();
  const QJsonObject report = QJsonDocument::fromJson(result.readAll()).object();
  if (project.isEmpty() || report.isEmpty()) {
    done(false, tr("The import wrote no result."));
    return;
  }
  m_finished = true;
  m_ticker->stop();
  // A batch's next file shows its progress in it (mitcad#1894).
  if (!m_keepProgress) {
    m_dialog->hide();
  }
  if (m_question != nullptr) {
    m_question->reject(); // (the import no longer waits for the answer)
  }
  tell(true, project, report, QString());
}

void F3dImport::done(bool ok, const QString& error) {
  if (m_finished) {
    return;
  }
  m_finished = true;
  if (m_ticker != nullptr) {
    m_ticker->stop();
  }
  if (m_dialog != nullptr) {
    m_dialog->hide();
  }
  if (m_question != nullptr) {
    m_question->reject();
  }
  tell(ok, QByteArray(), QJsonObject(), error);
}

void F3dImport::tell(bool ok, const QByteArray& design, const QJsonObject& result, const QString& error) {
  std::function<void()> now = [this, ok, design, result, error] {
    emit finished(ok, design, result, error);
    deleteLater();
  };
  if (m_delivery) {
    m_delivery(this, std::move(now));
  } else {
    now();
  }
}

} // namespace mitcad
