// SPDX-License-Identifier: MIT
// mitcad-cli render (mitcad#48, docs/rendering.md "Final render"): a
// design's visible bodies rendered to an image file without the user
// interface, for scripts. The command line
// tool makes the scene and the job as File > Render Image does
// (app/render/RenderBatch) and runs the render worker mitcad-render in its
// batch mode, which writes the image; it shares the application's Qt Core
// and Gui for that, but not its windows.

#include "render.hpp"
#include "render-scene.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <exception>
#include <initializer_list>
#include <iostream>
#include <string>
#include <map>
#include <memory>
#include <optional>
#include <vector>

#include <QCoreApplication>
#include <QDir>
#include <QEventLoop>
#include <QFileInfo>
#include <QHash>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLoggingCategory>
#include <QSet>
#include <QTemporaryDir>

#include <Bnd_Box.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "framework/Appearances.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad_bridge/lib.h"
#include "render/RenderBatch.hpp"
#include "render/RenderDevice.hpp"
#include "render/RenderScene.hpp"
#include "rust/cxx.h"

namespace mitcad::cli {

namespace {

QJsonValue query(const mitcad::Document& document, const QString& name) { return renderQuery(document, name); }

const char* const kUsage = R"(usage: mitcad-cli render <file.mitcad|script.json> -o <image> [--view <name>]
         [--shot <name>] [--display-state <name>] [--size WxH] [--samples N] [--time-limit SECONDS] [--format png|png16|jpeg|exr]
         [--quality 1-100] [--transparent] [--no-denoise] [--device auto|cpu|cuda|<id>]
         [--worker <mitcad-render>]
       mitcad-cli render --list-devices [--worker <mitcad-render>])";

int usage(const std::string& problem) {
  std::cerr << "mitcad-cli: " << problem << "\n" << kUsage << "\n";
  return 2;
}

} // namespace

QJsonValue renderQuery(const mitcad::Document& document, const QString& name) {
  const std::string answer(document.query("{\"query\": \"" + name.toStdString() + "\"}"));
  const QJsonDocument parsed = QJsonDocument::fromJson(QByteArray::fromStdString(answer));
  return parsed.isArray() ? QJsonValue(parsed.array()) : QJsonValue(parsed.object());
}

DocumentScene documentScene(const mitcad::Document& document, const QString& folder, const QJsonArray& instances) {
  // The application's scene (app/render/DocumentScene.cpp, mitcad#5547),
  // read from the document.
  render::SceneModel model;
  model.query = [&document](const QJsonObject& request) {
    const std::string answer(document.query(QJsonDocument(request).toJson(QJsonDocument::Compact).toStdString()));
    const QJsonDocument parsed = QJsonDocument::fromJson(QByteArray::fromStdString(answer));
    return parsed.isArray() ? QJsonValue(parsed.array()) : QJsonValue(parsed.object());
  };
  model.bodyShape = [&document](const QString& uid) -> std::shared_ptr<geometry::Shape> {
    return document.body_shape(uid.toStdString());
  };
  return render::documentScene(model, folder, instances);
}

void renderBackground(const QJsonObject& settings, QColor& top, QColor& bottom) {
  top = QColor(247, 248, 250);
  bottom = QColor(223, 227, 234);
  const QJsonObject background = settings.value(QStringLiteral("background")).toObject();
  if (background.value(QStringLiteral("mode")).toString() == QLatin1String("color")) {
    top = bottom = colorOf(background.value(QStringLiteral("color")));
  }
}

int render(int argc, char* argv[], const OpenPart& open) {
  std::string input;
  std::string output;
  QString viewName;
  // A render shot's camera and Display State, or a Display State of its own
  // (mitcad#5538): the bodies the state shows, without applying it.
  QString shotName;
  QString displayState;
  bool displayStateGiven = false;
  QJsonObject change; // of the output section
  QString worker;
  QString device = QStringLiteral("auto"); // the render device (mitcad#50)
  bool listDevices = false;
  for (int i = 2; i < argc; ++i) {
    const std::string arg = argv[i];
    const bool more = i + 1 < argc;
    if ((arg == "-o" || arg == "--output") && more) {
      output = argv[++i];
    } else if (arg == "--view" && more) {
      viewName = QString::fromLocal8Bit(argv[++i]);
    } else if (arg == "--shot" && more) {
      shotName = QString::fromLocal8Bit(argv[++i]);
    } else if (arg == "--display-state" && more) {
      displayState = QString::fromLocal8Bit(argv[++i]);
      displayStateGiven = true;
    } else if (arg == "--size" && more) {
      const QStringList parts = QString::fromLatin1(argv[++i]).split(QLatin1Char('x'));
      bool widthOk = false;
      bool heightOk = false;
      const int width = parts.value(0).toInt(&widthOk);
      const int height = parts.value(1).toInt(&heightOk);
      if (parts.size() != 2 || !widthOk || !heightOk) {
        return usage("--size needs WIDTHxHEIGHT in pixels, such as 1920x1080");
      }
      change.insert(QStringLiteral("width"), width);
      change.insert(QStringLiteral("height"), height);
      change.insert(QStringLiteral("aspect"), QStringLiteral("fixed"));
    } else if (arg == "--samples" && more) {
      bool ok = false;
      change.insert(QStringLiteral("samples"), QString::fromLatin1(argv[++i]).toInt(&ok));
      if (!ok) {
        return usage("--samples needs a number");
      }
    } else if (arg == "--time-limit" && more) {
      bool ok = false;
      change.insert(QStringLiteral("time_limit"), QString::fromLatin1(argv[++i]).toDouble(&ok));
      if (!ok) {
        return usage("--time-limit needs seconds");
      }
    } else if (arg == "--quality" && more) {
      bool ok = false;
      change.insert(QStringLiteral("quality"), QString::fromLatin1(argv[++i]).toInt(&ok));
      if (!ok) {
        return usage("--quality needs a number");
      }
    } else if (arg == "--format" && more) {
      change.insert(QStringLiteral("format"), QString::fromLatin1(argv[++i]));
    } else if (arg == "--transparent") {
      change.insert(QStringLiteral("transparent"), true);
    } else if (arg == "--no-denoise") {
      change.insert(QStringLiteral("denoise"), false);
    } else if (arg == "--worker" && more) {
      worker = QString::fromLocal8Bit(argv[++i]);
    } else if (arg == "--device" && more) {
      device = QString::fromLocal8Bit(argv[++i]);
    } else if (arg == "--list-devices") {
      listDevices = true;
    } else if (input.empty() && !arg.empty() && arg[0] != '-') {
      input = arg;
    } else {
      return usage("unexpected argument '" + arg + "'");
    }
  }
  if (listDevices) {
    // The worker's devices (mitcad#50): what --device takes.
    QCoreApplication app(argc, argv);
    if (worker.isEmpty()) {
      worker = render::workerExecutable();
    }
    const render::RenderDeviceList list = render::renderDeviceList(worker);
    if (list.devices.isEmpty()) {
      std::cerr << "mitcad-cli: no render devices: " << list.error.toStdString() << "\n";
      return 1;
    }
    if (const QString skipped = list.skippedReason(); !skipped.isEmpty()) {
      std::cerr << "Warning: " << skipped.toStdString() << "\n";
    }
    for (const render::RenderDevice& entry : list.devices) {
      std::printf("%s\t%s\t%s%s\n", entry.type.toUtf8().constData(), entry.id.toUtf8().constData(),
                  entry.name.toUtf8().constData(), entry.denoiserAvailable ? " (supports device denoising)" : "");
    }
    return 0;
  }
  if (input.empty() || output.empty()) {
    return usage(input.empty() ? "no design to render" : "no image file (-o)");
  }
  // The format from the file's extension unless given.
  const QString outputPath = QFileInfo(QString::fromLocal8Bit(output.c_str())).absoluteFilePath();
  const QString suffix = QFileInfo(outputPath).suffix().toLower();
  if (!change.contains(QStringLiteral("format"))) {
    if (suffix == QLatin1String("jpg") || suffix == QLatin1String("jpeg")) {
      change.insert(QStringLiteral("format"), QStringLiteral("jpeg"));
    } else if (suffix == QLatin1String("exr")) {
      change.insert(QStringLiteral("format"), QStringLiteral("exr"));
    } else if (suffix != QLatin1String("png")) {
      return usage("the image's format: --format, or a file ending in .png, .jpg or .exr");
    }
  }

  QCoreApplication app(argc, argv);
  // The worker's own messages (Cycles' log) are the application's debug
  // log; here only warnings and the progress lines.
  QLoggingCategory::setFilterRules(QStringLiteral("*.debug=false"));
  if (worker.isEmpty()) {
    worker = render::workerExecutable();
  }
  if (worker.isEmpty()) {
    std::cerr << "mitcad-cli: no render worker: mitcad-render is not next to mitcad-cli (or give --worker)\n";
    return 1;
  }

  rust::Box<mitcad::Document> document = open(input);
  // The options through the model, which checks them; the file is not
  // saved.
  if (!change.isEmpty()) {
    document->command(QJsonDocument(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_render_settings")},
                                                {QStringLiteral("output"), change}})
                          .toJson(QJsonDocument::Compact)
                          .toStdString());
  }
  // The format of a .png stays the settings' (8 or 16 bits).
  QJsonObject settings = query(*document, QStringLiteral("render_settings")).toObject();
  const QJsonObject outputSettings = settings.value(QStringLiteral("output")).toObject();
  const QString format = outputSettings.value(QStringLiteral("format")).toString();
  if (suffix == QLatin1String("png") && format != QLatin1String("png") && format != QLatin1String("png16")) {
    return usage("a .png file needs --format png or png16");
  }
  // Without a view, the image's aspect is width x height.
  const QSize size = render::outputSize(outputSettings, -1.0);
  const double aspect = static_cast<double>(size.width()) / size.height();

  // A render shot (mitcad#5538): its camera, and its Display State unless
  // --display-state chooses another (or none, with "").
  QJsonObject shot;
  if (!shotName.isEmpty()) {
    if (!viewName.isEmpty()) {
      return usage("give --view or --shot, not both");
    }
    QStringList names;
    for (const QJsonValue& value : settings.value(QStringLiteral("shots")).toArray()) {
      const QJsonObject candidate = value.toObject();
      names << candidate.value(QStringLiteral("name")).toString();
      if (candidate.value(QStringLiteral("name")).toString() == shotName ||
          candidate.value(QStringLiteral("id")).toString() == shotName) {
        shot = candidate;
      }
    }
    if (shot.isEmpty()) {
      std::cerr << "mitcad-cli: no shot '" << shotName.toStdString() << "': the design's shots are "
                << (names.isEmpty() ? QStringLiteral("none") : names.join(QStringLiteral(", "))).toStdString()
                << "\n";
      return 1;
    }
    if (!displayStateGiven) {
      displayState = shot.value(QStringLiteral("display_state")).toString();
    }
  }

  // The visible bodies as placed, with their looks (render-scene.hpp): those
  // the design shows, or those a Display State shows without applying it
  // (mitcad#5538). A shot's state the design no longer has renders what the
  // design shows, with a warning; a state given on the command line must be
  // there.
  QJsonArray instances;
  if (!displayState.isEmpty()) {
    try {
      const QJsonObject request{{QStringLiteral("query"), QStringLiteral("instances")},
                                {QStringLiteral("display_state"), displayState}};
      const std::string answer(document->query(QJsonDocument(request).toJson(QJsonDocument::Compact).toStdString()));
      instances = QJsonDocument::fromJson(QByteArray::fromStdString(answer)).array();
    } catch (const std::exception& error) {
      if (displayStateGiven) {
        std::cerr << "mitcad-cli: " << error.what() << "\n";
        return 1;
      }
      std::cerr << "Warning: the shot's display state is gone: the image shows what the design shows\n";
      displayState.clear();
    }
  }
  if (displayState.isEmpty()) {
    instances = query(*document, QStringLiteral("instances")).toArray();
  }
  const QString folder = QFileInfo(QString::fromLocal8Bit(input.c_str())).absolutePath();
  DocumentScene scene = documentScene(*document, folder, instances);
  const std::vector<render::SceneBody>& bodies = scene.bodies;
  // Bodies absurdly far apart (mitcad#7852): a standard view frames the group
  // Fit frames, and every image is rendered about the one its camera looks at.
  const std::vector<Bnd_Box> groups = render::sceneGroups(scene, std::max(size.width(), size.height()));
  const Bnd_Box& box = groups.empty() ? scene.box : groups.front();
  for (const QString& line : scene.missingTextures) {
    std::cerr << "mitcad-cli: a texture image is not drawn: " << line.toStdString() << "\n";
  }

  // The camera: a shot's, a named view, a standard view fitted to the
  // bodies, or the design's Home view, else the isometric one.
  render::Camera camera;
  bool found = false;
  if (!shot.isEmpty()) {
    // A shot keeps its camera as a named view does (mitcad#2013).
    camera = render::namedViewCamera(shot, aspect);
    found = true;
  }
  const QJsonArray named = query(*document, QStringLiteral("named_views")).toArray();
  const QString wanted = viewName.isEmpty() ? QStringLiteral("Home") : viewName;
  for (const QJsonValue& view : named) {
    if (!found && view.toObject().value(QStringLiteral("name")).toString() == wanted) {
      camera = render::namedViewCamera(view.toObject(), aspect);
      found = true;
    }
  }
  const QString standard = viewName.isEmpty() || viewName.compare(QLatin1String("home"), Qt::CaseInsensitive) == 0
                               ? QStringLiteral("iso")
                               : viewName.toLower();
  // The standard views fitted as the Render workspace fits them
  // (render::fittedCamera, shared since mitcad#5432).
  gp_Dir direction;
  gp_Dir up;
  if (!found && render::standardViewAxes(standard == QLatin1String("isometric") ? QStringLiteral("iso") : standard,
                                         direction, up)) {
    camera = render::fittedCamera(direction, up, box, aspect);
    found = true;
  }
  if (!found) {
    QStringList names;
    for (const QJsonValue& view : named) {
      names << view.toObject().value(QStringLiteral("name")).toString();
    }
    std::cerr << "mitcad-cli: no view '" << viewName.toStdString() << "': the design's named views are "
              << (names.isEmpty() ? QStringLiteral("none") : names.join(QStringLiteral(", "))).toStdString()
              << "; the standard views are front, back, left, right, top, bottom and iso\n";
    return 1;
  }

  render::frameGroup(camera, size, groups);
  // About that group's middle where it is far from the design's origin
  // (mitcad#7853).
  const render::SceneUpdate placed = render::sceneOf(bodies);
  const render::Origin origin = render::originOf(camera, render::sceneBox(placed));

  QTemporaryDir dir;
  if (!dir.isValid()) {
    std::cerr << "mitcad-cli: no temporary folder: " << dir.errorString().toStdString() << "\n";
    return 1;
  }
  const QString scenePath = dir.filePath(QStringLiteral("scene.glb"));
  std::string error;
  if (!render::writeSceneFile(placed, QDir::toNativeSeparators(scenePath).toStdString(), error, origin)) {
    std::cerr << "mitcad-cli: the scene cannot be written: " << error << "\n";
    return 1;
  }
  QColor top;
  QColor bottom;
  renderBackground(settings, top, bottom);
  QJsonObject job = render::finalJob(settings, folder, scenePath, render::finalView(camera, size), outputPath, top,
                                     bottom, QString(), origin);
  job.insert(QStringLiteral("device"), device);

  render::FinalRender final;
  QEventLoop loop;
  int status = 1;
  int lastSamples = -1;
  QObject::connect(&final, &render::FinalRender::progress, &loop,
                   [&lastSamples](int samples, int total, double seconds, double) {
                     if (samples != lastSamples) {
                       lastSamples = samples;
                       std::fprintf(stderr, "Rendering: %d of %d samples, %.1f s\n", samples, total, seconds);
                     }
                   });
  QObject::connect(&final, &render::FinalRender::warning, &loop, [](const QString& message) {
    std::cerr << "Warning: " << message.toStdString() << "\n";
  });
  QObject::connect(&final, &render::FinalRender::finished, &loop,
                   [&](const QString& path, const QSize& rendered, int samples, double seconds) {
                     std::printf("Rendered %s: %d x %d pixels, %d samples in %.2f s (%s, %zu bodies, on %s)\n",
                                 QDir::toNativeSeparators(path).toLocal8Bit().constData(), rendered.width(),
                                 rendered.height(), samples, seconds, format.toLatin1().constData(),
                                 bodies.size(), final.deviceLabel().toUtf8().constData());
                     status = 0;
                     loop.quit();
                   });
  QObject::connect(&final, &render::FinalRender::failed, &loop, [&](const QString& reason) {
    std::cerr << "mitcad-cli: the render failed: " << reason.toStdString() << "\n";
    status = 1;
    loop.quit();
  });
  // When it cannot start, failed() comes from the event loop too.
  final.start(worker, job, dir.filePath(QStringLiteral("job.json")));
  loop.exec();
  return status;
}

} // namespace mitcad::cli
