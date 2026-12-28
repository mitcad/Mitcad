#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Checks that a macOS application bundle is self-contained and runs on its
# architecture (Apple Silicon or Intel): for every Mach-O file in it (executables, dylibs, frameworks,
# Qt plug-ins)
#   - `otool -L` lists only system libraries (/System, /usr/lib) and
#     libraries that are inside the bundle (@rpath, @executable_path,
#     @loader_path), never a path of the build or of the machine that made
#     it (/opt, /Users, /usr/local, a build directory);
#   - every such @-reference resolves to a file in the bundle, the way dyld
#     searches it;
#   - the rpaths are relative (@...), so that they leak no build path;
#   - `lipo -archs` contains the bundle's architecture: arm64, or x86_64
#     for the separate Intel Mac build (mitcad#2994), its executable's.
# It also checks Info.plist, the executable, the icon and the licence
# texts, signed OIDN CPU/Metal modules (including the embedded Metal kernels),
# Cycles' complete Metal runtime source tree against its manifest,
# the built-in texture images once (in Resources/textures, no copy built
# into a program, mitcad#2323), that no symbolic link leaves the bundle,
# that OCCT cannot bind its coalesced functions to the executables, and
# that the bundle's program reads the chat's WebP and PDF references
# (`--chat-references`, mitcad#5480) and gamepads (`--gamepads`, the SDL 3
# in Contents/Frameworks, mitcad#7318).
#
# Runs on macOS only (otool, lipo, plutil). Bash 3.2 compatible.
# Usage: tools/check-bundle-macos.sh <path to Mitcad.app>
set -euo pipefail

if [ $# -ne 1 ] || [ ! -d "$1" ]; then
  echo "usage: $0 <path to the .app bundle>" >&2
  exit 2
fi
bundle=$(cd "$1" && pwd -P)
contents="$bundle/Contents"
SCRIPT_DIR=$(cd "$(dirname "$0")" && pwd)
# shellcheck source=tools/dev-env/versions.sh
. "$SCRIPT_DIR/dev-env/versions.sh"

failures=0
fail() {
  echo "FAIL: ${1#"$bundle"/}: $2"
  failures=$((failures + 1))
}

# --- The bundle's own files ---------------------------------------------------
plist="$contents/Info.plist"
exe=""
preview=0
if [ ! -f "$plist" ]; then
  fail "$plist" "Info.plist is missing"
elif ! plutil -lint "$plist" >/dev/null; then
  fail "$plist" "Info.plist is not a valid property list"
else
  plist_value() { /usr/libexec/PlistBuddy -c "Print :$1" "$plist" 2>/dev/null || true; }
  exe_name=$(plist_value CFBundleExecutable)
  icon_name=$(plist_value CFBundleIconFile)
  exe="$contents/MacOS/$exe_name"
  if [ -z "$exe_name" ] || [ ! -x "$exe" ]; then
    fail "$plist" "CFBundleExecutable '$exe_name' is not an executable in Contents/MacOS"
    exe=""
  fi
  case "$icon_name" in *.icns) ;; *) icon_name="$icon_name.icns" ;; esac
  if [ "$icon_name" = ".icns" ] || [ ! -f "$contents/Resources/$icon_name" ]; then
    fail "$plist" "the icon (CFBundleIconFile) is missing from Contents/Resources"
  fi
  if [ -z "$(plist_value CFBundleIdentifier)" ]; then
    fail "$plist" "CFBundleIdentifier is empty"
  fi
  if [ "$(plist_value CFBundleIdentifier)" = org.mitcad.3dxware-test ]; then
    preview=1
    for key in CFBundleDocumentTypes UTExportedTypeDeclarations UTImportedTypeDeclarations; do
      if /usr/libexec/PlistBuddy -c "Print :$key" "$plist" >/dev/null 2>&1; then
        fail "$plist" "the 3DxWare test application must omit $key"
      fi
    done
    if [ "$(plist_value LSEnvironment:MITCAD_NO_UPDATE_CHECK)" != 1 ]; then
      fail "$plist" "the 3DxWare test application must disable updates"
    fi
  fi
  # Keep Finder/Open With and Dock drops aligned with the actual opener.
  # Every document type lists extensions explicitly, including the native
  # type, and non-system UTIs must have an exported/imported declaration.
  document_extensions=""
  document_index=0
  while [ -n "$(plist_value "CFBundleDocumentTypes:$document_index:CFBundleTypeName")" ]; do
    document="CFBundleDocumentTypes:$document_index"
    role=$(plist_value "$document:CFBundleTypeRole")
    rank=$(plist_value "$document:LSHandlerRank")
    extension_index=0
    while extension=$(plist_value "$document:CFBundleTypeExtensions:$extension_index") && [ -n "$extension" ]; do
      document_extensions="$document_extensions
$extension"
      if [ "$extension" = mitcad ]; then
        if [ "$role" != Editor ] || [ "$rank" != Owner ]; then
          fail "$plist" ".mitcad must remain Editor/Owner"
        fi
      elif [ "$role" != Viewer ] || [ "$rank" != Alternate ]; then
        fail "$plist" ".$extension must be Viewer/Alternate"
      fi
      extension_index=$((extension_index + 1))
    done
    if [ "$extension_index" -eq 0 ]; then
      fail "$plist" "document type $document_index has no explicit extensions"
    fi
    type_index=0
    while type_id=$(plist_value "$document:LSItemContentTypes:$type_index") && [ -n "$type_id" ]; do
      case "$type_id" in
        public.*) ;;
        *)
          declared=0
          for type_group in UTExportedTypeDeclarations UTImportedTypeDeclarations; do
            declaration_index=0
            while identifier=$(plist_value "$type_group:$declaration_index:UTTypeIdentifier") && [ -n "$identifier" ]; do
              if [ "$identifier" = "$type_id" ]; then declared=1; fi
              declaration_index=$((declaration_index + 1))
            done
          done
          if [ "$declared" -ne 1 ]; then fail "$plist" "document UTI $type_id has no declaration"; fi
          ;;
      esac
      type_index=$((type_index + 1))
    done
    if [ "$type_index" -eq 0 ]; then fail "$plist" "document type $document_index has no UTI"; fi
    document_index=$((document_index + 1))
  done
  declared_extensions=$(printf '%s\n' "$document_extensions" | sed '/^$/d' | tr '[:upper:]' '[:lower:]' | sort -u)
  if ! supported_extensions=$(awk '
    /^const Suffix kSuffixes\[\] = \{$/ { in_suffixes = 1; next }
    in_suffixes && /^};$/ { complete = 1; exit }
    in_suffixes && /^[[:space:]]*\{"[a-z0-9_]+",[[:space:]]*FileKind::[[:alnum:]_]+\},?$/ {
      split($0, fields, "\"")
      print fields[2]
      found = 1
    }
    END { if (!found || !complete) exit 1 }
  ' "$SCRIPT_DIR/../app/files/FileFormats.cpp" | sort -u); then
    fail "$plist" "could not read the supported extensions from the kSuffixes table in FileFormats.cpp"
  elif [ "$preview" -eq 0 ] && [ "$declared_extensions" != "$supported_extensions" ]; then
    fail "$plist" "document extensions differ from FileFormats.cpp (expected: $(echo "$supported_extensions" | tr '\n' ' '); declared: $(echo "$declared_extensions" | tr '\n' ' '))"
  fi
fi
# The native look of the widgets is a plug-in that macdeployqt leaves out
# unless it is asked for; without it Qt falls back to its own cross-platform style.
if [ ! -f "$contents/PlugIns/styles/libqmacstyle.dylib" ]; then
  fail "$contents/PlugIns/styles/libqmacstyle.dylib" "the macOS widget style plug-in is missing"
fi
# File › Print (mitcad#1089): Qt's print support, which macdeployqt copies
# as the app links it.
if [ ! -d "$contents/Frameworks/QtPrintSupport.framework" ]; then
  fail "$contents/Frameworks/QtPrintSupport.framework" "Qt's print support is missing"
fi
if ! ls "$contents/Resources/licenses/"* >/dev/null 2>&1; then
  fail "$contents/Resources/licenses" "the licence texts are missing"
fi
# The interface languages (mitcad#1460): the catalogue of each language of
# app/translations/languages.txt in Resources/translations, Qt's own for
# Finnish, Italian, Japanese, Simplified Chinese, Ukrainian, Brazilian
# Portuguese, Spanish, German, French and Polish.
# The pseudo-language is only for tests.
while read -r code _; do
  case $code in '' | '#'*) continue ;; esac
  if [ ! -s "$contents/Resources/translations/mitcad_$code.qm" ]; then
    fail "$contents/Resources/translations/mitcad_$code.qm" "the catalogue of the language $code is missing"
  fi
done < "$SCRIPT_DIR/../app/translations/languages.txt"
if [ ! -s "$contents/Resources/translations/qtbase_fi.qm" ]; then
  fail "$contents/Resources/translations/qtbase_fi.qm" "Qt's Finnish catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_it.qm" ]; then
  fail "$contents/Resources/translations/qtbase_it.qm" "Qt's Italian catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_ja.qm" ]; then
  fail "$contents/Resources/translations/qtbase_ja.qm" "Qt's Japanese catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_zh_CN.qm" ]; then
  fail "$contents/Resources/translations/qtbase_zh_CN.qm" "Qt's Simplified Chinese catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_uk.qm" ]; then
  fail "$contents/Resources/translations/qtbase_uk.qm" "Qt's Ukrainian catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_pt_BR.qm" ]; then
  fail "$contents/Resources/translations/qtbase_pt_BR.qm" "Qt's Brazilian Portuguese catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_pt_PT.qm" ]; then
  fail "$contents/Resources/translations/qtbase_pt_PT.qm" "Qt's European Portuguese catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_es.qm" ]; then
  fail "$contents/Resources/translations/qtbase_es.qm" "Qt's Spanish catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_de.qm" ]; then
  fail "$contents/Resources/translations/qtbase_de.qm" "Qt's German catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_fr.qm" ]; then
  fail "$contents/Resources/translations/qtbase_fr.qm" "Qt's French catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_pl.qm" ]; then
  fail "$contents/Resources/translations/qtbase_pl.qm" "Qt's Polish catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_hu.qm" ]; then
  fail "$contents/Resources/translations/qtbase_hu.qm" "Qt's Hungarian catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_cs.qm" ]; then
  fail "$contents/Resources/translations/qtbase_cs.qm" "Qt's Czech catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_ko.qm" ]; then
  fail "$contents/Resources/translations/qtbase_ko.qm" "Qt's Korean catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_bg.qm" ]; then
  fail "$contents/Resources/translations/qtbase_bg.qm" "Qt's Bulgarian catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_ro.qm" ]; then
  fail "$contents/Resources/translations/qtbase_ro.qm" "Qt's Romanian catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_hr.qm" ]; then
  fail "$contents/Resources/translations/qtbase_hr.qm" "Qt's Croatian catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_el.qm" ]; then
  fail "$contents/Resources/translations/qtbase_el.qm" "The Greek Qt dialog catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_nl.qm" ]; then
  fail "$contents/Resources/translations/qtbase_nl.qm" "Qt's Dutch catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_ga.qm" ]; then
  fail "$contents/Resources/translations/qtbase_ga.qm" "The Irish Qt dialog catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_lv.qm" ]; then
  fail "$contents/Resources/translations/qtbase_lv.qm" "Qt's Latvian catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_mt.qm" ]; then
  fail "$contents/Resources/translations/qtbase_mt.qm" "The Maltese Qt dialog catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_lt.qm" ]; then
  fail "$contents/Resources/translations/qtbase_lt.qm" "The Lithuanian Qt dialog catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_sv.qm" ]; then
  fail "$contents/Resources/translations/qtbase_sv.qm" "Qt's Swedish catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_sk.qm" ]; then
  fail "$contents/Resources/translations/qtbase_sk.qm" "Qt's Slovak catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_sl.qm" ]; then
  fail "$contents/Resources/translations/qtbase_sl.qm" "The Slovenian Qt dialog catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_da.qm" ]; then
  fail "$contents/Resources/translations/qtbase_da.qm" "Qt's Danish catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_et.qm" ]; then
  fail "$contents/Resources/translations/qtbase_et.qm" "The Estonian Qt dialog catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_tr.qm" ]; then
  fail "$contents/Resources/translations/qtbase_tr.qm" "Qt's Turkish catalogue is missing"
fi
if [ ! -s "$contents/Resources/translations/qtbase_vi.qm" ]; then
  fail "$contents/Resources/translations/qtbase_vi.qm" "The Vietnamese Qt dialog catalogue is missing"
fi
if [ -e "$contents/Resources/translations/mitcad_xx.qm" ]; then
  fail "$contents/Resources/translations/mitcad_xx.qm" "the tests' pseudo-language is in the bundle"
fi
# The built-in woods' and panels' textures (mitcad#2186), once, as files in
# Resources/textures, which mitcad and mitcad-cli read at run time
# (mitcad#2218): each image of core/model-base/textures.
for image in "$SCRIPT_DIR"/../core/model-base/textures/*.jpg; do
  if [ ! -s "$contents/Resources/textures/$(basename "$image")" ]; then
    fail "$contents/Resources/textures/$(basename "$image")" "the built-in texture image is missing"
  fi
done
# ... and only there (mitcad#2323, as tools/appimage-test.sh, mitcad#2251):
# no program in Contents/MacOS carries a copy of them built in, as mitcad
# and mitcad-cli each did with include_bytes! before mitcad#2218 (the
# bundle then had the images twice). A run of 64 bytes from the middle of
# each image is looked for in each file of Contents/MacOS (perl: macOS has
# it, python3 only with the developer tools).
if ! texture_copies=$(perl -e '
  use strict;
  use warnings;
  sub slurp {
    my ($path) = @_;
    open(my $fh, "<:raw", $path) or die "$path: $!\n";
    local $/;
    my $data = <$fh>;
    close($fh);
    return defined($data) ? $data : "";
  }
  my ($images, $programs) = @ARGV;
  opendir(my $dir, $images) or die "$images: $!\n";
  my @needles;
  for my $name (sort grep { /\.jpg\z/ } readdir($dir)) {
    my $data = slurp("$images/$name");
    push(@needles, [$name, substr($data, int(length($data) / 2), 64)]);
  }
  closedir($dir);
  opendir($dir, $programs) or die "$programs: $!\n";
  for my $name (sort readdir($dir)) {
    my $path = "$programs/$name";
    next if -l $path || !-f $path;
    my $data = slurp($path);
    for my $needle (@needles) {
      print("$name: $needle->[0]\n") if index($data, $needle->[1]) >= 0;
    }
  }
  closedir($dir);
' "$SCRIPT_DIR/../core/model-base/textures" "$contents/MacOS"); then
  fail "$contents/MacOS" "could not look for texture images in the programs"
elif [ -n "$texture_copies" ]; then
  fail "$contents/MacOS" "programs carry the texture images built in: $(echo "$texture_copies" | head -3 | tr '\n' ' ')"
fi
# QtKeychain is linked statically (cmake/Keychain.cmake): its licence text.
if [ ! -f "$contents/Resources/licenses/QtKeychain-BSD-3-Clause.txt" ]; then
  fail "$contents/Resources/licenses/QtKeychain-BSD-3-Clause.txt" "QtKeychain's licence text is missing"
fi
# SDL 3 for Test Flight's gamepads (mitcad#7318, cmake/Gamepad.cmake): the
# program loads it at run time, so no reference to it is seen below.
if [ ! -s "$contents/Frameworks/libSDL3.0.dylib" ]; then
  fail "$contents/Frameworks/libSDL3.0.dylib" "SDL 3, which reads gamepads, is missing"
fi
if [ ! -s "$contents/Resources/licenses/sdl3-copyright.txt" ]; then
  fail "$contents/Resources/licenses/sdl3-copyright.txt" "SDL 3's licence text is missing"
fi

# Every bundle includes the render worker, its dynamically opened denoiser
# devices and their notices; the Mach-O checks below cover their linked
# dependency graph.
licenses="$contents/Resources/licenses"
worker="$contents/MacOS/mitcad-render"
# Old incremental build bundles can retain removed experiment targets. CMake's
# BUNDLE install copies the directory, so reject these even if signed correctly.
for obsolete in mitcad-frame-bootstrap-probe libmitcad-render-probe-runtime.dylib; do
  if [ -e "$contents/MacOS/$obsolete" ] || [ -L "$contents/MacOS/$obsolete" ]; then
    fail "$contents/MacOS/$obsolete" "obsolete bootstrap experiment must not be shipped"
  fi
done
if [ ! -x "$worker" ]; then
  fail "$worker" "the renderer is not an executable in Contents/MacOS"
fi
render_service="$contents/XPCServices/org.mitcad.renderer.xpc"
if [ ! -x "$render_service/Contents/MacOS/mitcad-render-service" ]; then
  fail "$render_service" "the private interactive renderer service is missing"
elif ! codesign --verify --strict "$render_service" 2>/dev/null; then
  fail "$render_service" "the private interactive renderer service has no valid code signature"
fi
if [ ! -f "$render_service/Contents/Info.plist" ] || ! plutil -lint "$render_service/Contents/Info.plist" >/dev/null; then
  fail "$render_service" "the private renderer's Info.plist is missing or invalid"
elif [ "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$render_service/Contents/Info.plist")" != org.mitcad.renderer ] || \
     [ "$(/usr/libexec/PlistBuddy -c 'Print :CFBundlePackageType' "$render_service/Contents/Info.plist")" != 'XPC!' ]; then
  fail "$render_service" "the private renderer's bundle identity or type is wrong"
fi
# Finder's thumbnails of designs (mitcad#1696): the Quick Look extension,
# signed with the App Sandbox (macOS loads app extensions only sandboxed),
# for the .mitcad type the application exports.
quicklook="$contents/PlugIns/MitCadThumbnails.appex"
quicklook_plist="$quicklook/Contents/Info.plist"
if [ "$preview" -eq 1 ]; then
  if [ -e "$quicklook" ]; then
    fail "$quicklook" "the 3DxWare test application must omit Quick Look registration"
  fi
else
  if [ ! -x "$quicklook/Contents/MacOS/MitCadThumbnails" ]; then
    fail "$quicklook" "the Quick Look thumbnail extension is missing"
  elif ! codesign --verify --strict "$quicklook" 2>/dev/null; then
    fail "$quicklook" "the Quick Look thumbnail extension has no valid code signature"
  elif ! codesign --display --entitlements - --xml "$quicklook" 2>/dev/null | grep -q com.apple.security.app-sandbox; then
    fail "$quicklook" "the Quick Look thumbnail extension is not signed with the App Sandbox"
  fi
  if [ ! -f "$quicklook_plist" ] || ! plutil -lint "$quicklook_plist" >/dev/null; then
    fail "$quicklook" "the Quick Look extension's Info.plist is missing or invalid"
  elif [ "$(/usr/libexec/PlistBuddy -c 'Print :NSExtension:NSExtensionPointIdentifier' "$quicklook_plist")" != \
         com.apple.quicklook.thumbnail ] || \
       [ "$(/usr/libexec/PlistBuddy -c 'Print :NSExtension:NSExtensionAttributes:QLSupportedContentTypes:0' "$quicklook_plist")" != \
         "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$plist").project" ]; then
    fail "$quicklook" "the Quick Look extension is not a thumbnail extension for the application's .mitcad type"
  fi
fi
# The bundle's architecture, its executable's: arm64 (Apple Silicon), or
# x86_64 for the separate Intel Mac build (mitcad#2994). Every Mach-O file
# must have a slice of it.
bundle_arch=arm64
if [ -n "$exe" ]; then
  exe_archs=$(lipo -archs "$exe" 2>/dev/null || true)
  case " $exe_archs " in
    *" arm64 "*) bundle_arch=arm64 ;;
    *" x86_64 "*) bundle_arch=x86_64 ;;
    *) fail "$exe" "neither an arm64 nor an x86_64 executable (architectures: ${exe_archs:-unknown})" ;;
  esac
fi
# The Intel Mac build (x86_64) has no sse2neon (an ARM header) and Open
# Image Denoise's CPU device only.
renderer_licenses="cycles/LICENSE openimagedenoise/LICENSE.txt openimagedenoise/third-party-programs.txt
                   embree-copyright.txt tbb-copyright.txt openimageio-copyright.txt
                   opencolorio-copyright.txt cgltf-copyright.txt"
oidn_devices="cpu"
if [ "$bundle_arch" = arm64 ]; then
  renderer_licenses="$renderer_licenses sse2neon-copyright.txt"
  oidn_devices="cpu metal"
fi
for license in $renderer_licenses; do
  if [ ! -s "$licenses/$license" ]; then
    fail "$licenses/$license" "the renderer's licence text is missing or empty"
  fi
done
if ! ls "$licenses/cycles/"*license*.txt >/dev/null 2>&1; then
  fail "$licenses/cycles" "the licence texts of Cycles' bundled code are missing"
fi
for device in $oidn_devices; do
  module="$contents/Frameworks/libOpenImageDenoise_device_$device.$OIDN_VERSION.dylib"
  if [ ! -s "$module" ]; then
    fail "$module" "Open Image Denoise's runtime-loaded $device device is missing or empty"
  elif ! codesign --verify --strict "$module" 2>/dev/null; then
    fail "$module" "Open Image Denoise's $device device has no valid code signature"
  fi
done
# OIDN 2.5.1's oidn_metal.cmake converts metal_kernels.metallib to C++ and
# embeds it in the signed Metal module. No external OIDN kernels are needed;
# bundling this module also covers the kernel resource and its integrity.

# Metal compiles from source at run time. The manifest covers every file
# exported from the pinned Cycles kernel and util trees, including the
# .metal entry point that a header-only or flat-kernel copy would lose.
cycles_runtime="$contents/Resources/cycles"
for resource in source/kernel/device/metal/kernel.metal source/kernel/device/metal/compat.h \
                source/kernel/device/metal/globals.h source/kernel/device/gpu/kernel.h \
                source/util/types.h source.sha256; do
  if [ ! -s "$cycles_runtime/$resource" ]; then
    fail "$cycles_runtime/$resource" "Cycles' Metal runtime source is missing or empty"
  fi
done
if [ -s "$cycles_runtime/source.sha256" ] && \
   ! (cd "$cycles_runtime" && shasum -a 256 -c source.sha256 >/dev/null); then
  fail "$cycles_runtime/source.sha256" "Cycles' runtime sources do not match the complete source manifest"
fi

# Symbolic links must stay inside the bundle: an absolute target is a path
# of the machine that built it.
while IFS= read -r -d '' link; do
  target=$(readlink "$link")
  case "$target" in
    /*) fail "$link" "absolute symbolic link to $target" ;;
  esac
done < <(find "$bundle" -type l -print0)

# --- Mach-O files ---------------------------------------------------------------
# The rpaths of a file, one per line (LC_RPATH entries).
rpaths_of() {
  otool -l "$1" | awk '
    $1 == "cmd" { in_rpath = ($2 == "LC_RPATH") }
    in_rpath && $1 == "path" {
      sub(/^[ \t]*path /, ""); sub(/ \(offset [0-9]+\)$/, "")
      if (!seen[$0]++) print # a universal file lists them once per slice
      in_rpath = 0
    }'
}

# Expands @executable_path and @loader_path in a path of a file.
expand_at() { # <path> <loader file>
  local executable_dir="$contents/MacOS"
  case "$2" in
    "$contents"/XPCServices/*.xpc/Contents/MacOS/*) executable_dir=$(dirname "$2") ;;
  esac
  case "$1" in
    @executable_path/*) echo "$executable_dir/${1#@executable_path/}" ;;
    @loader_path/*) echo "$(dirname "$2")/${1#@loader_path/}" ;;
    *) echo "$1" ;;
  esac
}

# The rpaths of the main executable also apply to every library it loads.
exe_rpaths=""
if [ -n "$exe" ]; then
  exe_rpaths=$(rpaths_of "$exe")
fi

# Does an @rpath/... reference of file $2 resolve to a file in the bundle,
# searching the rpaths of the file and then those of the executable, as dyld
# does?
rpath_resolves() { # <@rpath/rest> <file>
  local rest=${1#@rpath/} entry
  while IFS= read -r entry; do
    [ -n "$entry" ] || continue
    [ -e "$(expand_at "$entry" "$2")/$rest" ] && return 0
  done <<EOF
$(rpaths_of "$2")
EOF
  while IFS= read -r entry; do
    [ -n "$entry" ] || continue
    [ -e "$(expand_at "$entry" "$exe")/$rest" ] && return 0
  done <<EOF
$exe_rpaths
EOF
  return 1
}

# Is $1 the install name of the file being checked (own_ids, set per file)?
nl='
'
is_own_id() {
  case "$nl$own_ids$nl" in
    *"$nl$1$nl"*) return 0 ;;
  esac
  return 1
}

macho_count=0
dep_count=0
while IFS= read -r -d '' file_path; do
  case "$(file -b "$file_path")" in
    Mach-O*) ;;
    *) continue ;;
  esac
  macho_count=$((macho_count + 1))

  # Architectures.
  archs=$(lipo -archs "$file_path" 2>/dev/null || true)
  case " $archs " in
    *" $bundle_arch "*) ;;
    *) fail "$file_path" "no $bundle_arch slice (architectures: ${archs:-unknown})" ;;
  esac

  # Own install name (the first line `otool -L` prints for a library).
  own_ids=$(otool -D "$file_path" 2>/dev/null | awk 'NR > 1 && !/:$/' | sort -u)

  # Linked libraries.
  while IFS= read -r dep; do
    [ -n "$dep" ] || continue
    dep_count=$((dep_count + 1))
    case "$dep" in
      /System/* | /usr/lib/*) ;;
      @rpath/*)
        if ! is_own_id "$dep" && ! rpath_resolves "$dep" "$file_path"; then
          fail "$file_path" "$dep is not found in the bundle by the rpaths"
        fi
        ;;
      @executable_path/* | @loader_path/*)
        if ! is_own_id "$dep" && [ ! -e "$(expand_at "$dep" "$file_path")" ]; then
          fail "$file_path" "$dep is not in the bundle"
        fi
        ;;
      *)
        fail "$file_path" "refers to $dep, which is outside the bundle and not a system library"
        ;;
    esac
  done <<EOF
$(otool -L "$file_path" | awk '/^[ \t]/ { print $1 }' | sort -u)
EOF

  # Rpaths.
  while IFS= read -r rpath; do
    [ -n "$rpath" ] || continue
    case "$rpath" in
      @*) ;;
      *) fail "$file_path" "absolute rpath $rpath" ;;
    esac
  done <<EOF
$(rpaths_of "$file_path")
EOF
done < <(find "$bundle" -type f -print0)

if [ "$macho_count" -eq 0 ]; then
  fail "$bundle" "no Mach-O files found"
fi

# The chat's WebP and PDF references (mitcad#5480): the bundle's program
# reads both (Qt's WebP plugin and QtPdf.framework deployed in it), whatever
# the build was configured with. It runs without a window or a display.
if [ -n "$exe" ]; then
  references=$("$exe" --chat-references 2>&1 || true)
  case "$references" in
    *"Chat references: WebP readable, PDF readable;"*)
      echo "ok   $references"
      gamepads=$("$exe" --gamepads 2>&1 || true)
      case "$gamepads" in
        *"Gamepads: readable"*) echo "ok   $gamepads" ;;
        *) fail "$exe" "the bundle cannot read gamepads: $gamepads" ;;
      esac
      ;;
    *"Chat references:"*) fail "$exe" "the bundle does not read both WebP and PDF files: $references" ;;
    *)
      if [ "$bundle_arch" != "$(uname -m)" ] && ! arch -"$bundle_arch" /usr/bin/true 2>/dev/null; then
        echo "note the $bundle_arch program cannot run on this $(uname -m) Mac: its chat references are not checked"
      else
        fail "$exe" "--chat-references did not say what the bundle reads: $references"
      fi
      ;;
  esac
fi

if [ -n "$exe" ] && ! bash "$SCRIPT_DIR/occt-own-functions-macos.sh" \
  "$contents/Frameworks" "$exe" "$contents/MacOS/mitcad-cli"; then
  fail "$bundle" "OCCT function bindings could not be verified"
fi

echo "$(basename "$bundle") ($bundle_arch): $macho_count Mach-O files, $dep_count library references checked, $failures problem(s)"
[ "$failures" -eq 0 ]
