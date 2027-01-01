// SPDX-License-Identifier: MIT
#include "render/DeviceProbe.hpp"

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <initializer_list>
#include <memory>
#include <thread>
#include <utility>

#include <QByteArray>
#include <QCoreApplication>
#include <QDeadlineTimer>
#include <QJsonDocument>
#include <QJsonObject>
#include <QProcess>
#include <QString>

#include "framework/WorkerEndText.hpp"
#include "render/RenderDevices.hpp"
#include "report/CrashHandler.hpp"

#ifdef _WIN32
#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#else
#include <sys/resource.h>
#endif

namespace mitcad::render {

namespace {

// A child whose worker is gone ends itself, later than the worker gives up
// on it (kProbeMilliseconds).
constexpr int kProbeEndMilliseconds = 20000;

// What the tests' switch does to that type: "crash", "hang" or nothing.
QString testedListing(const QString& type) {
  const QStringList test = qEnvironmentVariable("MITCAD_RENDER_TEST_GPU_LISTING").split(QLatin1Char(':'));
  return test.size() == 2 && test.at(0) == type ? test.at(1) : QString();
}

// Without the runtime's own clean-up, which may crash or hang as well.
[[noreturn]] void endProbe(int status) {
#ifdef _WIN32
  TerminateProcess(GetCurrentProcess(), static_cast<UINT>(status));
#endif
  std::_Exit(status);
}

#ifndef __APPLE__

// How long a type may take to list its devices: loading a GPU's driver can
// take seconds on a busy computer.
constexpr int kProbeMilliseconds = 15000;

// A type's child, and what it found.
struct Probe {
  GpuTypeInfo info;
  std::vector<DeviceInfo> devices;
  std::unique_ptr<QProcess> process;
  QDeadlineTimer deadline;
};

// The child's answer: the line of JSON with the type; drivers may print
// lines of their own. False without one.
bool readAnswer(const QByteArray& output, Probe& probe) {
  for (const QByteArray& line : output.split('\n')) {
    const QJsonObject answer = QJsonDocument::fromJson(line.trimmed()).object();
    if (answer.value(QStringLiteral("gpu_type")).toString().toStdString() != probe.info.type) {
      continue;
    }
    probe.info.missing = answer.value(QStringLiteral("missing")).toString().toStdString();
    for (const QJsonValue& gpu : answer.value(QStringLiteral("gpus")).toArray()) {
      probe.info.unsupported.push_back(gpu.toString().toStdString());
    }
    for (const QJsonValue& value : answer.value(QStringLiteral("devices")).toArray()) {
      const QJsonObject found = value.toObject();
      DeviceInfo device;
      device.id = found.value(QStringLiteral("id")).toString().toStdString();
      device.type = probe.info.type;
      device.name = found.value(QStringLiteral("name")).toString().toStdString();
      device.denoiserAvailable = found.value(QStringLiteral("denoiser_available")).toBool();
      probe.devices.push_back(device);
    }
    return true;
  }
  return false;
}

void startProbe(Probe& probe) {
  const QString type = QString::fromStdString(probe.info.type);
  probe.process = std::make_unique<QProcess>();
  probe.deadline.setRemainingTime(testedListing(type) == QLatin1String("hang") ? 2000 : kProbeMilliseconds);
  probe.process->start(QCoreApplication::applicationFilePath(), {QLatin1String(kProbeArgument), type});
}

void finishProbe(Probe& probe) {
  QProcess& process = *probe.process;
  if (process.state() != QProcess::NotRunning) {
    process.waitForFinished(static_cast<int>(std::max<qint64>(100, probe.deadline.remainingTime())));
  }
  QString why;
  if (process.error() == QProcess::FailedToStart) {
    probe.info.missing = kGpuMissingProbe;
    why = process.errorString();
  } else if (process.state() != QProcess::NotRunning) {
    probe.info.missing = kGpuMissingTimeout;
    process.kill();
    if (!process.waitForFinished(1000)) {
      // Stuck inside the system's driver: QProcess would wait for it in
      // its destructor. It is left to end when it can.
      (void)probe.process.release();
      return;
    }
  } else if (process.exitStatus() != QProcess::NormalExit || process.exitCode() != 0 ||
             !readAnswer(process.readAllStandardOutput(), probe)) {
    probe.info.missing = kGpuMissingCrashed;
    why = workerEndText(process.exitCode(), process.exitStatus() == QProcess::CrashExit);
  }
  // What the drivers and Cycles said goes on to the application's log.
  const QByteArray said = process.readAllStandardError();
  std::fwrite(said.constData(), 1, static_cast<std::size_t>(said.size()), stderr);
  if (!why.isEmpty()) {
    std::fprintf(stderr, "render-gpu-probe %s failed: %s\n", probe.info.type.c_str(), qPrintable(why));
  }
}

#endif // __APPLE__

// Why a type was skipped, in words after its name; empty when it was not.
std::string skippedReason(const GpuTypeInfo& type) {
  if (type.missing == kGpuMissingCrashed) {
    return "its driver stopped while MitCad looked for devices";
  }
  if (type.missing == kGpuMissingTimeout) {
    return "its driver did not answer while MitCad looked for devices";
  }
  return type.missing == kGpuMissingProbe ? "MitCad could not look for its devices" : "";
}

} // namespace

// Open Image Denoise loads the module of every GPU type it was built with,
// and each looks for its devices through the type's runtime. Its documented
// variables switch off those that these device types do not denoise on.
void keepDenoisers(const std::vector<std::string>& types) {
#ifdef __APPLE__
  (void)types;
#else
  const auto uses = [&types](std::initializer_list<const char*> names) {
    return std::any_of(names.begin(), names.end(), [&types](const char* name) {
      return std::find(types.begin(), types.end(), name) != types.end();
    });
  };
  if (!uses({"CUDA", "OPTIX"})) {
    qputenv("OIDN_DEVICE_CUDA", "0");
  }
  if (!uses({"HIP"})) {
    qputenv("OIDN_DEVICE_HIP", "0");
  }
  if (!uses({"ONEAPI"})) {
    qputenv("OIDN_DEVICE_SYCL", "0");
  }
#endif
}

bool wasSkipped(const GpuTypeInfo& type) { return !skippedReason(type).empty(); }

DeviceListing listDevices(const std::string& kernelFolder, const std::vector<std::string>& skip) {
  DeviceListing listing;
  std::vector<std::string> types = cyclesGpuTypes();
#ifdef __APPLE__
  (void)skip;
  listing.devices = cyclesDevices(kernelFolder, types);
  for (const std::string& type : types) {
    listing.types.push_back(cyclesGpuType(kernelFolder, type));
  }
#else
  if (const std::string tested =
          qEnvironmentVariable("MITCAD_RENDER_TEST_GPU_LISTING").section(QLatin1Char(':'), 0, 0).toStdString();
      !tested.empty() && std::find(types.begin(), types.end(), tested) == types.end()) {
    types.push_back(tested);
  }
  listing.devices = cyclesDevices(kernelFolder, {});
  // All at once: together they take as long as the slowest driver.
  std::vector<Probe> probes(types.size());
  for (std::size_t i = 0; i < types.size(); ++i) {
    probes[i].info.type = types[i];
    if (std::find(skip.begin(), skip.end(), types[i]) != skip.end()) {
      probes[i].info.missing = kGpuMissingTimeout;
    } else {
      startProbe(probes[i]);
    }
  }
  for (Probe& probe : probes) {
    if (probe.process) {
      finishProbe(probe);
    }
    if (const std::string reason = skippedReason(probe.info); !reason.empty()) {
      std::fprintf(stderr, "render-gpu-skipped %s: %s\n", probe.info.type.c_str(), reason.c_str());
    }
    listing.types.push_back(probe.info);
  }
  // The devices in Cycles' own order of the types.
  for (const char* type : {"CUDA", "OPTIX", "HIP", "ONEAPI"}) {
    for (const Probe& probe : probes) {
      if (probe.info.type == type) {
        listing.devices.insert(listing.devices.end(), probe.devices.begin(), probe.devices.end());
      }
    }
  }
#endif
  return listing;
}

DeviceListing devicesFor(const std::vector<std::string>& choices, const std::string& kernelFolder,
                         const std::vector<std::string>& skip) {
#ifdef __APPLE__
  (void)choices;
  return listDevices(kernelFolder, skip);
#else
  DeviceListing listing;
  if (std::all_of(choices.begin(), choices.end(), [](const std::string& choice) {
        return QString::fromStdString(choice).compare(QLatin1String(kDeviceCpu), Qt::CaseInsensitive) == 0;
      })) {
    listing.devices = cyclesDevices(kernelFolder, {});
  } else {
    listing = listDevices(kernelFolder, skip);
  }
  std::vector<std::string> used;
  for (const std::string& choice : choices) {
    std::string message;
    used.push_back(chooseDevice(choice, listing.devices, message).type);
  }
  keepDenoisers(used);
  return listing;
#endif
}

std::string skippedNote(const std::string& choice, const DeviceListing& listing) {
  for (const GpuTypeInfo& type : listing.types) {
    const std::string reason = skippedReason(type);
    if (!reason.empty() &&
        QString::fromStdString(choice).startsWith(QString::fromStdString(type.type), Qt::CaseInsensitive)) {
      return " (" + type.type + " was skipped: " + reason + ")";
    }
  }
  return {};
}

QJsonArray gpuTypesJson(const std::vector<GpuTypeInfo>& types) {
  QJsonArray list;
  for (const GpuTypeInfo& type : types) {
    QJsonObject entry{{QStringLiteral("type"), QString::fromStdString(type.type)}};
    if (!type.missing.empty()) {
      entry.insert(QStringLiteral("missing"), QString::fromStdString(type.missing));
    }
    if (!type.unsupported.empty()) {
      QJsonArray gpus;
      for (const std::string& name : type.unsupported) {
        gpus.append(QString::fromStdString(name));
      }
      entry.insert(QStringLiteral("gpus"), gpus);
    }
    list.append(entry);
  }
  return list;
}

void prepareProbe() {
#ifdef _WIN32
  SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX);
#ifdef _MSC_VER
  _set_abort_behavior(0, _WRITE_ABORT_MSG | _CALL_REPORTFAULT);
#endif
#else
  const rlimit none{0, 0};
  setrlimit(RLIMIT_CORE, &none);
#endif
  std::thread([] {
    std::this_thread::sleep_for(std::chrono::milliseconds(kProbeEndMilliseconds));
    endProbe(1);
  }).detach();
}

void runProbe(const std::string& type, const std::string& kernelFolder) {
  try {
    keepDenoisers({type});
    const GpuTypeInfo info = cyclesGpuType(kernelFolder, type);
    QJsonArray devices;
    for (const DeviceInfo& device : cyclesDevices(kernelFolder, {type})) {
      if (device.type == type) {
        devices.append(QJsonObject{{QStringLiteral("id"), QString::fromStdString(device.id)},
                                   {QStringLiteral("name"), QString::fromStdString(device.name)},
                                   {QStringLiteral("denoiser_available"), device.denoiserAvailable}});
      }
    }
    QJsonObject answer = gpuTypesJson({info}).at(0).toObject();
    answer.insert(QStringLiteral("gpu_type"), QString::fromStdString(type));
    answer.insert(QStringLiteral("devices"), devices);
    // On a line of its own after whatever a driver printed.
    const QByteArray line = '\n' + QJsonDocument(answer).toJson(QJsonDocument::Compact) + '\n';
    std::fwrite(line.constData(), 1, static_cast<std::size_t>(line.size()), stdout);
    std::fflush(stdout);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "render-gpu-probe %s: %s\n", type.c_str(), error.what());
    std::fflush(stderr);
    endProbe(1);
  } catch (...) {
    endProbe(1);
  }
  std::fflush(stderr);
  endProbe(0);
}

void testGpuListing(const char* type) {
  const QString test = testedListing(QString::fromLatin1(type));
  if (test == QLatin1String("crash")) {
    crash::crashNow();
  }
  while (test == QLatin1String("hang")) {
    std::this_thread::sleep_for(std::chrono::seconds(1));
  }
}

} // namespace mitcad::render
