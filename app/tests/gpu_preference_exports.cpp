// SPDX-License-Identifier: MIT
//
// app.windows-gpu-preference-exports (mitcad#2743): the Windows executable
// given as the argument exports NvOptimusEnablement and
// AmdPowerXpressRequestHighPerformance (platform/windows/
// HighPerformanceGpu.cpp), which the graphics drivers of a computer with two
// graphics cards read to start it on the dedicated one. Each holds 0 in the
// file (mitcad#2874): the start sets them to 1 only where the decision in
// platform/GpuPreference.hpp asks for the dedicated GPU.
//
// The file's PE export table is read directly (no loader, no dumpbin): the
// export directory, its names and their addresses, and the 32-bit values
// those addresses hold in the file's sections.

#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <fstream>
#include <iterator>
#include <map>
#include <string>
#include <vector>

namespace {

struct Image {
  std::vector<unsigned char> bytes;

  bool has(std::size_t offset, std::size_t size) const {
    return offset <= bytes.size() && size <= bytes.size() - offset;
  }
  std::uint16_t u16(std::size_t offset) const {
    return static_cast<std::uint16_t>(bytes[offset] | (bytes[offset + 1] << 8));
  }
  std::uint32_t u32(std::size_t offset) const {
    return static_cast<std::uint32_t>(bytes[offset]) | (static_cast<std::uint32_t>(bytes[offset + 1]) << 8) |
           (static_cast<std::uint32_t>(bytes[offset + 2]) << 16) |
           (static_cast<std::uint32_t>(bytes[offset + 3]) << 24);
  }
};

struct Section {
  std::uint32_t virtualAddress = 0;
  std::uint32_t virtualSize = 0;
  std::uint32_t rawOffset = 0;
  std::uint32_t rawSize = 0;
};

// The file offset of a relative virtual address, or false when no section's
// stored data holds it.
bool fileOffset(const std::vector<Section>& sections, std::uint32_t rva, std::size_t& offset) {
  for (const Section& section : sections) {
    const std::uint32_t extent = section.virtualSize > section.rawSize ? section.virtualSize : section.rawSize;
    if (rva >= section.virtualAddress && rva - section.virtualAddress < extent) {
      const std::uint32_t inside = rva - section.virtualAddress;
      if (inside >= section.rawSize) {
        return false;
      }
      offset = static_cast<std::size_t>(section.rawOffset) + inside;
      return true;
    }
  }
  return false;
}

// The executable's exported names with the 32-bit value at each one's
// address; false with a reason when the file is not a PE image or has no
// export table.
bool readExports(const Image& image, std::map<std::string, std::uint32_t>& values, std::string& reason) {
  if (!image.has(0, 0x40) || image.bytes[0] != 'M' || image.bytes[1] != 'Z') {
    reason = "not an executable (no MZ header)";
    return false;
  }
  const std::size_t pe = image.u32(0x3c);
  if (!image.has(pe, 24) || image.u32(pe) != 0x00004550U) {
    reason = "not a PE image (no PE signature)";
    return false;
  }
  const std::size_t coff = pe + 4;
  const std::uint16_t sectionCount = image.u16(coff + 2);
  const std::uint16_t optionalSize = image.u16(coff + 16);
  const std::size_t optional = coff + 20;
  if (!image.has(optional, optionalSize) || optionalSize < 2) {
    reason = "the optional header is cut short";
    return false;
  }
  const std::uint16_t magic = image.u16(optional);
  std::size_t directories = 0;
  if (magic == 0x10b) {
    directories = optional + 96;
  } else if (magic == 0x20b) {
    directories = optional + 112;
  } else {
    reason = "unknown optional header kind";
    return false;
  }
  // The data directories' count is the 4 bytes before them.
  if (directories + 8 > optional + optionalSize || image.u32(directories - 4) < 1) {
    reason = "the image has no data directories";
    return false;
  }
  const std::uint32_t exportRva = image.u32(directories);
  const std::uint32_t exportSize = image.u32(directories + 4);
  if (exportRva == 0 || exportSize == 0) {
    reason = "the executable exports nothing";
    return false;
  }

  std::vector<Section> sections;
  const std::size_t table = optional + optionalSize;
  for (std::size_t index = 0; index < sectionCount; ++index) {
    const std::size_t entry = table + index * 40;
    if (!image.has(entry, 40)) {
      reason = "the section table is cut short";
      return false;
    }
    Section section;
    section.virtualSize = image.u32(entry + 8);
    section.virtualAddress = image.u32(entry + 12);
    section.rawSize = image.u32(entry + 16);
    section.rawOffset = image.u32(entry + 20);
    sections.push_back(section);
  }

  std::size_t directory = 0;
  if (!fileOffset(sections, exportRva, directory) || !image.has(directory, 40)) {
    reason = "the export directory is outside the file's sections";
    return false;
  }
  const std::uint32_t functionCount = image.u32(directory + 20);
  const std::uint32_t nameCount = image.u32(directory + 24);
  std::size_t functions = 0;
  std::size_t names = 0;
  std::size_t ordinals = 0;
  if (!fileOffset(sections, image.u32(directory + 28), functions) ||
      !fileOffset(sections, image.u32(directory + 32), names) ||
      !fileOffset(sections, image.u32(directory + 36), ordinals) ||
      !image.has(functions, static_cast<std::size_t>(functionCount) * 4) ||
      !image.has(names, static_cast<std::size_t>(nameCount) * 4) ||
      !image.has(ordinals, static_cast<std::size_t>(nameCount) * 2)) {
    reason = "the export tables are outside the file's sections";
    return false;
  }
  for (std::size_t index = 0; index < nameCount; ++index) {
    std::size_t nameOffset = 0;
    if (!fileOffset(sections, image.u32(names + index * 4), nameOffset)) {
      continue;
    }
    std::string name;
    while (nameOffset < image.bytes.size() && image.bytes[nameOffset] != 0) {
      name.push_back(static_cast<char>(image.bytes[nameOffset]));
      ++nameOffset;
    }
    const std::uint16_t ordinal = image.u16(ordinals + index * 2);
    if (ordinal >= functionCount) {
      continue;
    }
    const std::uint32_t address = image.u32(functions + static_cast<std::size_t>(ordinal) * 4);
    std::size_t valueOffset = 0;
    if (fileOffset(sections, address, valueOffset) && image.has(valueOffset, 4)) {
      values[name] = image.u32(valueOffset);
    } else {
      // Exported, but its value is not stored in the file (zero-filled data).
      values[name] = 0;
    }
  }
  return true;
}

}  // namespace

int main(int argc, char** argv) {
  if (argc != 2) {
    std::fprintf(stderr, "usage: test_gpu_preference_exports <path of mitcad.exe>\n");
    return 2;
  }
  std::ifstream file(argv[1], std::ios::binary);
  if (!file) {
    std::fprintf(stderr, "FAIL: cannot read %s\n", argv[1]);
    return 1;
  }
  Image image;
  image.bytes.assign(std::istreambuf_iterator<char>(file), std::istreambuf_iterator<char>());

  std::map<std::string, std::uint32_t> values;
  std::string reason;
  if (!readExports(image, values, reason)) {
    std::fprintf(stderr, "FAIL: %s: %s\n", argv[1], reason.c_str());
    return 1;
  }
  int failures = 0;
  for (const char* wanted : {"NvOptimusEnablement", "AmdPowerXpressRequestHighPerformance"}) {
    const auto found = values.find(wanted);
    if (found == values.end()) {
      std::fprintf(stderr, "FAIL: %s is not exported\n", wanted);
      ++failures;
    } else if (found->second != 0) {
      std::fprintf(stderr, "FAIL: %s is %lu in the file, expected 0\n", wanted,
                   static_cast<unsigned long>(found->second));
      ++failures;
    } else {
      std::printf("ok: %s = 0\n", wanted);
    }
  }
  return failures == 0 ? 0 : 1;
}
