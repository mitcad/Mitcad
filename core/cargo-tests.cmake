# SPDX-License-Identifier: MIT
# The crates' tests in ctest (core/CMakeLists.txt, mitcad#101), in script
# mode, with the arguments after "--":
#
#   cmake -DCARGO=<cargo> -DMANIFEST=<core/Cargo.toml> -DLIST=<file> -P cargo-tests.cmake
#         -- build [--release] <package>...
#     Builds the test binaries of the packages in one cargo run and lists
#     them in LIST, a line per binary: the package, its folder, the target
#     and the binary, separated by tabs. The run builds what cargo test
#     --no-run does, but goes on after a crate that does not compile
#     (--keep-going, which cargo test has not); it fails then all the same,
#     with the errors of every such crate in its output. LIST is emptied when
#     the build begins and written when it has passed, so after a failed
#     build it names nothing rather than an earlier build's binaries. The
#     build runs with a job count the memory allows (cargo_jobs below), and
#     after it the profile's folder in CARGO_TARGET_DIR is swept of what the build
#     did not name (sweep below; MITCAD_CARGO_SWEEP=0 turns that off).
#     The build holds a lock of LIST (LIST.lock, a POSIX lock that holds
#     across the hosts sharing the folder, mitcad#2995) from its start to
#     its end.
#     With MITCAD_CARGO_MESSAGES naming a folder, cargo's JSON messages go
#     into <folder>/<debug|release>.json as cargo prints them, so that the
#     test runner sees each crate's test binaries as they are linked and
#     starts that crate's tests before the build has ended (mitcad#2906,
#     tools/testrun/README.md "The crates' tests by crate").
#   cmake -DCARGO=<cargo> -DMANIFEST=<core/Cargo.toml> -DLIST=<file> -P cargo-tests.cmake
#         -- doc [--release] <package>...
#     The packages' documentation tests (cargo test --doc), under the same
#     lock of LIST as the build, so that no sweep of the build runs while
#     they compile in the same folder. With MITCAD_DOCTEST_PACKAGES set:
#     only the packages it names, space-separated ("all": every one,
#     "none": none, which tools/check-all.sh sets without --full since
#     mitcad#3884; --full leaves it unset and runs every package's).
#   cmake -P cargo-tests.cmake -- sweep <debug|release> <messages file>
#     The sweep alone (CARGO_TARGET_DIR set as for the build) with the JSON
#     messages of a build saved in a file (the build's cargo command below,
#     --message-format json-render-diagnostics), as of the file's time;
#     MITCAD_CARGO_SWEEP=dry finds and counts without removing. For timing
#     and checking the sweep on a real target folder.
#   cmake -DLIST=<file> [-DTEST_NAME=<ctest>] -P cargo-tests.cmake -- run <package> [<argument>...]
#     Runs the package's test binaries in the package's folder, as cargo
#     test does, with libtest's arguments (a filter, --skip <filter>); on
#     Windows with a temporary folder of the run's own (see below), named
#     after TEST_NAME, the package and the arguments. An integration test
#     binary (tests/<group>/main.rs, several files of tests as its modules,
#     mitcad#2496) runs each of its tests in a process of its own (see
#     below); the unit tests of a library or program run in one process,
#     as cargo test runs them. With MITCAD_CARGO_BINARIES naming a file
#     (the test runner's table of the package's binaries, written while the
#     build still runs, mitcad#2906) its lines are read instead of LIST's;
#     so do "parts" below.
#   cmake -DLIST=<file> -P cargo-tests.cmake -- parts <package> <filter>...
#     Checks the parts a package's tests run in: those of each filter, and
#     the rest (--skip of every filter). Together they must list each test
#     of the package's binaries (--list) exactly once, and each filter must
#     match a test (else it is left from a module renamed or removed).
#   cmake -DLIST=<file> -P cargo-tests.cmake -- names <out file> [<package>...]
#     Writes the tests of the binaries in LIST (of the packages, or all),
#     a line per test: the package, the target and the test, separated by
#     tabs. For comparing the tests of two builds
#     (tools/rust-test-groups/check-rust-test-groups.py --compare).
cmake_minimum_required(VERSION 3.24)

# The arguments after "--".
set(args)
set(after FALSE)
math(EXPR last "${CMAKE_ARGC} - 1")
foreach(i RANGE ${last})
  if(after)
    list(APPEND args "${CMAKE_ARGV${i}}")
  elseif("${CMAKE_ARGV${i}}" STREQUAL "--")
    set(after TRUE)
  endif()
endforeach()
list(POP_FRONT args mode)

# package_name(<id> <out>): the name in a cargo package id, in the form
# path+file:///.../vcs#mitcad-vcs@0.2.0, path+file:///.../name#0.2.0 (the
# name is the folder's) or the older "mitcad-vcs 0.2.0 (path+file:///...)".
function(package_name id out)
  if(id MATCHES "#([^#@]+)@[^#]*$")
    set(${out} "${CMAKE_MATCH_1}" PARENT_SCOPE)
  elseif(id MATCHES "/([^/#]+)#[^#@]*$")
    set(${out} "${CMAKE_MATCH_1}" PARENT_SCOPE)
  elseif(id MATCHES "^([^ ]+) ")
    set(${out} "${CMAKE_MATCH_1}" PARENT_SCOPE)
  else()
    message(FATAL_ERROR "cannot read the package id ${id}")
  endif()
endfunction()

# binaries(<package> <out>): the package's lines of LIST, each the folder,
# the target and the binary separated by "|"; of MITCAD_CARGO_BINARIES when
# it names a file (the package's table the test runner wrote as soon as the
# build had linked the package's test binaries, mitcad#2906).
function(binaries package out)
  set(list_file "${LIST}")
  if(NOT "$ENV{MITCAD_CARGO_BINARIES}" STREQUAL "" AND EXISTS "$ENV{MITCAD_CARGO_BINARIES}")
    set(list_file "$ENV{MITCAD_CARGO_BINARIES}")
  endif()
  if(NOT EXISTS "${list_file}")
    message(FATAL_ERROR "${list_file} is missing: the test binaries were not built")
  endif()
  file(READ "${list_file}" text)
  string(REPLACE "\n" ";" lines "${text}")
  set(found)
  foreach(line IN LISTS lines)
    if(line STREQUAL "")
      continue()
    endif()
    string(REPLACE "\t" ";" fields "${line}")
    list(POP_FRONT fields name)
    if(name STREQUAL package)
      list(JOIN fields "|" entry)
      list(APPEND found "${entry}")
    endif()
  endforeach()
  if(NOT found)
    message(FATAL_ERROR "no test binaries of ${package} in ${list_file}")
  endif()
  set(${out} "${found}" PARENT_SCOPE)
endfunction()

# list_tests(<binary> <folder> <out> [<argument>...]): the tests the binary
# runs with these arguments (libtest's --list).
function(list_tests binary folder out)
  execute_process(COMMAND "${binary}" --list --format terse ${ARGN} WORKING_DIRECTORY "${folder}"
    OUTPUT_VARIABLE listed RESULT_VARIABLE status)
  if(NOT status EQUAL 0)
    message(FATAL_ERROR "${binary} --list failed (${status})")
  endif()
  string(REGEX MATCHALL "[^\n]+: test" tests "${listed}")
  list(TRANSFORM tests REPLACE ": test$" "")
  set(${out} "${tests}" PARENT_SCOPE)
endfunction()

# cargo_jobs(): sets CARGO_BUILD_JOBS for the test build unless it is set
# already (mitcad#796): one job per 2.5 GiB of the memory available now
# (MITCAD_CARGO_JOB_MIB, in MiB, changes the 2.5 GiB), at least one and at
# most the logical cores. A rustc job of the test build (a large crate, or a
# test binary's link with its dependencies' debug information) takes up to
# about 2.5 GiB; with a job per core, 16 jobs ran a Windows VM of 10-19 GB
# out of memory after the crates were split. On Linux the limit of the
# cgroup the build runs in (a systemd scope or slice of check-all or
# mitcad-testrun) counts too: its memory.max less its anonymous memory
# (its page cache is reclaimed when needed), at each level up to the root.
function(cargo_jobs)
  # The native macOS scheduler keeps two compiler jobs within its reserved
  # headroom. Also cap direct CTest runs, without increasing a caller's
  # smaller job count. Other platforms leave this unset.
  set(max_jobs 0)
  if("$ENV{MITCAD_CARGO_MAX_JOBS}" MATCHES "^[1-9][0-9]*$")
    set(max_jobs "$ENV{MITCAD_CARGO_MAX_JOBS}")
  endif()
  if(NOT "$ENV{CARGO_BUILD_JOBS}" STREQUAL "")
    if(max_jobs GREATER 0 AND "$ENV{CARGO_BUILD_JOBS}" MATCHES "^[1-9][0-9]*$"
        AND "$ENV{CARGO_BUILD_JOBS}" GREATER max_jobs)
      set(ENV{CARGO_BUILD_JOBS} ${max_jobs})
    endif()
    message("cargo jobs: $ENV{CARGO_BUILD_JOBS} (CARGO_BUILD_JOBS)")
    return()
  endif()
  set(per_job 2560)
  if("$ENV{MITCAD_CARGO_JOB_MIB}" MATCHES "^[1-9][0-9]*$")
    set(per_job "$ENV{MITCAD_CARGO_JOB_MIB}")
  endif()
  cmake_host_system_information(RESULT available QUERY AVAILABLE_PHYSICAL_MEMORY)
  cmake_host_system_information(RESULT cores QUERY NUMBER_OF_LOGICAL_CORES)
  if(NOT available MATCHES "^[0-9]+$" OR NOT cores MATCHES "^[1-9][0-9]*$")
    if(max_jobs GREATER 0)
      set(ENV{CARGO_BUILD_JOBS} 1)
      message("cargo jobs: 1 (the memory or the cores could not be read; bounded compiler jobs)")
    else()
      message("cargo jobs: cargo's default (the memory or the cores could not be read)")
    endif()
    return()
  endif()
  set(source "available")
  if(CMAKE_HOST_UNIX AND EXISTS "/proc/self/cgroup")
    file(STRINGS "/proc/self/cgroup" groups REGEX "^0::/")
    list(LENGTH groups count)
    if(count EQUAL 1)
      string(REGEX REPLACE "^0::" "" group "${groups}")
      string(REGEX REPLACE "/+$" "" dir "/sys/fs/cgroup${group}")
      while(dir MATCHES "^/sys/fs/cgroup/.")
        if(EXISTS "${dir}/memory.max" AND EXISTS "${dir}/memory.stat")
          file(READ "${dir}/memory.max" max)
          string(STRIP "${max}" max)
          file(STRINGS "${dir}/memory.stat" anon REGEX "^anon [0-9]+$")
          string(REGEX REPLACE "^anon " "" anon "${anon}")
          if(max MATCHES "^[0-9]+$" AND anon MATCHES "^[0-9]+$")
            set(left 0)
            if(max GREATER anon)
              math(EXPR left "(${max} - ${anon}) / 1048576")
            endif()
            if(left LESS available)
              set(available ${left})
              set(source "left in ${dir}")
            endif()
          endif()
        endif()
        get_filename_component(dir "${dir}" DIRECTORY)
      endwhile()
    endif()
  endif()
  math(EXPR jobs "${available} / ${per_job}")
  if(jobs GREATER cores)
    set(jobs ${cores})
  endif()
  if(max_jobs GREATER 0 AND jobs GREATER max_jobs)
    set(jobs ${max_jobs})
  endif()
  if(jobs LESS 1)
    set(jobs 1)
  endif()
  set(ENV{CARGO_BUILD_JOBS} ${jobs})
  message("cargo jobs: ${jobs} (${available} MiB ${source}, ${per_job} MiB a job, ${cores} cores)")
endfunction()

# The hash cargo puts in the names of a unit's files and folders,
# <name>-<hash>: 16 lowercase hexadecimal digits.
string(REPEAT "[0-9a-f]" 16 hex16)

# under(<path> <folder> <out>): whether the path is the folder or inside it
# (without regard to case on Windows).
function(under path folder out)
  set(path "${path}/")
  set(folder "${folder}/")
  if(CMAKE_HOST_WIN32)
    string(TOLOWER "${path}" path)
    string(TOLOWER "${folder}" folder)
  endif()
  string(FIND "${path}" "${folder}" at)
  if(at EQUAL 0)
    set(${out} TRUE PARENT_SCOPE)
  else()
    set(${out} FALSE PARENT_SCOPE)
  endif()
endfunction()

# entry_size(<path> <out>): the size in bytes of a file, or of the files in
# a folder (links not followed).
function(entry_size path out)
  set(total 0)
  if(NOT IS_DIRECTORY "${path}")
    if(EXISTS "${path}" AND NOT IS_SYMLINK "${path}")
      file(SIZE "${path}" total)
    endif()
    set(${out} ${total} PARENT_SCOPE)
    return()
  endif()
  file(GLOB_RECURSE files LIST_DIRECTORIES false "${path}/*")
  foreach(file IN LISTS files)
    if(EXISTS "${file}" AND NOT IS_SYMLINK "${file}")
      file(SIZE "${file}" size)
      math(EXPR total "${total} + ${size}")
    endif()
  endforeach()
  set(${out} ${total} PARENT_SCOPE)
endfunction()

# stale(<kind> <path>): removes a file or folder of the sweep (counted
# and sized by kind) with the next batch (remove_doomed), unless it was written
# after the build started (by another build in the same folder). Macros,
# run in sweep's scope: a function would copy the batch and the counts
# into its caller for each entry, and a profile's folder can hold a
# million stale files (split debug information: a .dwo file per codegen
# unit of every build, mitcad#1224), where the list of all of them, copied
# for each, kept the sweep running for hours.
macro(stale kind path)
  file(TIMESTAMP "${path}" stale_modified "%s" UTC)
  if(stale_modified MATCHES "^[0-9]+$" AND stale_modified LESS started)
    if(IS_DIRECTORY "${path}")
      entry_size("${path}" stale_size)
    elseif(EXISTS "${path}")
      file(SIZE "${path}" stale_size)
    else()
      set(stale_size 0)
    endif()
    math(EXPR count_${kind} "${count_${kind}} + 1")
    math(EXPR bytes_${kind} "${bytes_${kind}} + ${stale_size}")
    list(APPEND doomed_batch "${path}")
    string(LENGTH "${path}" stale_length)
    math(EXPR doomed_length "${doomed_length} + ${stale_length} + 3")
    if(doomed_length GREATER doomed_limit)
      remove_doomed()
    endif()
  endif()
endmacro()

# remove_doomed(): removes the batch by cmake -E rm, which reports what it
# cannot remove (a file in use) without failing the build, and counts
# what is left (doomed_left); with MITCAD_CARGO_SWEEP=dry nothing is
# removed.
macro(remove_doomed)
  if(doomed_batch AND NOT sweep_dry)
    execute_process(COMMAND "${CMAKE_COMMAND}" -E rm -rf -- ${doomed_batch} RESULT_VARIABLE doomed_status)
    if(NOT doomed_status EQUAL 0)
      foreach(doomed_path IN LISTS doomed_batch)
        if(EXISTS "${doomed_path}")
          math(EXPR doomed_left "${doomed_left} + 1")
        endif()
      endforeach()
    endif()
  endif()
  set(doomed_batch)
  set(doomed_length 0)
endmacro()

# json(<out> <mode> <json> <member|index>...): string(JSON) that keeps its
# first error in json_error instead of failing the script.
function(json out mode text)
  string(JSON value ERROR_VARIABLE error ${mode} "${text}" ${ARGN})
  if(error AND NOT json_error)
    set(json_error "${error}" PARENT_SCOPE)
  endif()
  set(${out} "${value}" PARENT_SCOPE)
endfunction()

# sweep(<profile>): after a successful build, removes from the profile's
# folder in CARGO_TARGET_DIR (debug or release) what the build did not name
# in its messages (mitcad#796), so that the folder stays about the size of
# one build: cargo keeps every unit it ever built there, and each change of
# a dependency's version, of the features, flags, environment, toolchain or
# the checkout's path builds new units beside the old ones. The build's
# units are its messages' compiler-artifact (built or fresh) and
# build-script-executed entries; the hashes in the paths they name are the
# units' (cargo names a unit's files and folders <name>-<hash> with the
# same hash). Removed, when they are older than the build's start:
# - deps/: the files and folders <name>-<hash>[.<extension>] with another
#   hash (.rlib, .rmeta, .d, .pdb, .exe, .dll, .lib, .exp, .dwo, .dSYM ...);
#   names without a hash and those of programs (bin targets, whose files
#   the messages name only by their copies outside deps/) stay;
# - .fingerprint/ and build/: the folders <name>-<hash> with another hash,
#   except fingerprints of programs and examples (same reason);
# - incremental/: the sessions of crates the build has no unit of, and of
#   a crate with more sessions than units the oldest ones (a session
#   removed only makes the crate's next change compile in full).
# Nothing outside these four folders of the profile's folder is touched,
# and nothing at all when the messages cannot be read or name no unit in
# that folder. Since what is removed was not part of the build, the next
# build of the same sources compiles nothing again.
# A build that compiled nothing and named the units of the last sweep left
# nothing to sweep: the folder is not read again (mitcad#7417: in a bundle
# check the build on a cluster node has just swept it, and core.cargo_build
# then took 20 to 56 s for 4 s of CPU time). The last sweep's units are kept
# as a checksum in CARGO_TARGET_DIR/swept-<profile>.txt. What a build that was
# stopped before its sweep left waits for the next build that compiles.
function(sweep profile)
  if("$ENV{MITCAD_CARGO_SWEEP}" STREQUAL "0")
    message("cargo sweep: off (MITCAD_CARGO_SWEEP=0)")
    return()
  endif()
  set(sweep_dry FALSE)
  if("$ENV{MITCAD_CARGO_SWEEP}" STREQUAL "dry")
    set(sweep_dry TRUE)
  endif()
  if("$ENV{CARGO_TARGET_DIR}" STREQUAL "")
    message("cargo sweep: skipped (CARGO_TARGET_DIR is not set)")
    return()
  endif()
  file(TO_CMAKE_PATH "$ENV{CARGO_TARGET_DIR}" target)
  cmake_path(ABSOLUTE_PATH target NORMALIZE)
  string(REGEX REPLACE "/+$" "" target "${target}")
  set(dir "${target}/${profile}")
  if(NOT IS_DIRECTORY "${dir}/deps")
    message("cargo sweep: skipped (no ${dir}/deps)")
    return()
  endif()

  # The build's units: their hashes (kept_<hash>), the units per crate
  # (units_<crate>) and the programs' crates (program_<crate>).
  string(REGEX MATCHALL "[^\n]*\"reason\":\"(compiler-artifact|build-script-executed)\"[^\n]*"
    lines "${messages}")
  set(units 0)
  set(inside 0)
  set(compiled FALSE)
  set(named)
  set(json_error)
  foreach(line IN LISTS lines)
    set(paths)
    json(reason GET "${line}" reason)
    if(reason STREQUAL "build-script-executed")
      json(out GET "${line}" out_dir)
      list(APPEND paths "${out}")
    elseif(reason STREQUAL "compiler-artifact")
      math(EXPR units "${units} + 1")
      json(fresh GET "${line}" fresh)
      if(NOT fresh)
        set(compiled TRUE)
      endif()
      json(name GET "${line}" target name)
      string(REPLACE "-" "_" crate "${name}")
      if(NOT crate MATCHES "^[A-Za-z0-9_]+$")
        set(json_error "the target name ${name}")
        break()
      endif()
      if(NOT DEFINED units_${crate})
        set(units_${crate} 0)
      endif()
      math(EXPR units_${crate} "${units_${crate}} + 1")
      list(APPEND named "${crate}")
      json(kinds GET "${line}" target kind)
      if(kinds MATCHES "\"(bin|example)\"")
        set(program_${crate} TRUE)
      endif()
      json(count LENGTH "${line}" filenames)
      if(count MATCHES "^[1-9][0-9]*$")
        math(EXPR last "${count} - 1")
        foreach(i RANGE ${last})
          json(file GET "${line}" filenames ${i})
          list(APPEND paths "${file}")
        endforeach()
      endif()
      json(executable GET "${line}" executable)
      if(NOT executable STREQUAL "")
        list(APPEND paths "${executable}")
      endif()
    endif()
    if(json_error)
      break()
    endif()
    foreach(path IN LISTS paths)
      file(TO_CMAKE_PATH "${path}" path)
      under("${path}" "${dir}" is_inside)
      if(is_inside)
        math(EXPR inside "${inside} + 1")
      endif()
      string(REGEX MATCHALL "-${hex16}" hashes "${path}")
      foreach(hash IN LISTS hashes)
        string(SUBSTRING "${hash}" 1 16 hash)
        set(kept_${hash} TRUE)
        list(APPEND named "${hash}")
      endforeach()
    endforeach()
  endforeach()
  if(json_error)
    message("cargo sweep: skipped (a message of cargo could not be read: ${json_error})")
    return()
  endif()
  if(units EQUAL 0 OR inside EQUAL 0)
    message("cargo sweep: skipped (the build named no unit in ${dir})")
    return()
  endif()
  # (Sorted: cargo names the units in the order they were done.)
  list(SORT named)
  string(SHA256 named "${named}")
  set(swept_file "${target}/swept-${profile}.txt")
  if(NOT compiled AND NOT sweep_dry AND EXISTS "${swept_file}")
    file(READ "${swept_file}" swept)
    if(swept STREQUAL named)
      message("cargo sweep of ${dir}: not needed, nothing built since the last one (${units} units)")
      return()
    endif()
  endif()

  set(started "${build_started}")
  # The batches of what is removed: a command line of at most 16000
  # characters on Windows (its limit is 32767), longer elsewhere, so that a
  # sweep of a million files starts a few hundred processes.
  set(doomed_batch)
  set(doomed_length 0)
  set(doomed_left 0)
  if(CMAKE_HOST_WIN32)
    set(doomed_limit 16000)
  else()
    set(doomed_limit 120000)
  endif()
  foreach(kind deps fingerprint build incremental)
    set(count_${kind} 0)
    set(bytes_${kind} 0)
  endforeach()

  # (The names are matched first and the match used in a second if():
  # an if() expands its variables before it evaluates MATCHES.)
  file(GLOB entries LIST_DIRECTORIES true "${dir}/deps/*")
  foreach(entry IN LISTS entries)
    if(NOT entry MATCHES "/([A-Za-z0-9_]+)-(${hex16})(\\.[^/]*)?$" OR IS_SYMLINK "${entry}")
      continue()
    endif()
    if(NOT DEFINED kept_${CMAKE_MATCH_2} AND NOT DEFINED program_${CMAKE_MATCH_1})
      stale(deps "${entry}")
    endif()
  endforeach()

  foreach(kind fingerprint build)
    if(kind STREQUAL "fingerprint")
      file(GLOB entries LIST_DIRECTORIES true "${dir}/.fingerprint/*")
    else()
      file(GLOB entries LIST_DIRECTORIES true "${dir}/build/*")
    endif()
    foreach(entry IN LISTS entries)
      get_filename_component(name "${entry}" NAME)
      if(NOT IS_DIRECTORY "${entry}" OR IS_SYMLINK "${entry}" OR NOT name MATCHES "-(${hex16})$")
        continue()
      endif()
      if(DEFINED kept_${CMAKE_MATCH_1})
        continue()
      endif()
      if(kind STREQUAL "fingerprint")
        file(GLOB programs "${entry}/bin-*" "${entry}/example-*")
        if(programs)
          continue()
        endif()
      endif()
      stale(${kind} "${entry}")
    endforeach()
  endforeach()

  # incremental/<crate>-<id>: the id is rustc's, not cargo's hash.
  file(GLOB entries LIST_DIRECTORIES true "${dir}/incremental/*")
  set(crates)
  foreach(entry IN LISTS entries)
    get_filename_component(name "${entry}" NAME)
    if(NOT IS_DIRECTORY "${entry}" OR IS_SYMLINK "${entry}" OR NOT name MATCHES "^([A-Za-z0-9_]+)-[0-9a-z]+$")
      continue()
    endif()
    set(crate "${CMAKE_MATCH_1}")
    if(NOT DEFINED units_${crate})
      stale(incremental "${entry}")
      continue()
    endif()
    file(TIMESTAMP "${entry}" modified "%s" UTC)
    list(APPEND sessions_${crate} "${modified}|${entry}")
    list(APPEND crates ${crate})
  endforeach()
  if(crates)
    list(REMOVE_DUPLICATES crates)
  endif()
  foreach(crate IN LISTS crates)
    list(LENGTH sessions_${crate} count)
    if(count GREATER "${units_${crate}}")
      list(SORT sessions_${crate})
      math(EXPR extra "${count} - ${units_${crate}}")
      list(SUBLIST sessions_${crate} 0 ${extra} old)
      foreach(session IN LISTS old)
        string(REGEX REPLACE "^[0-9]*\\|" "" session "${session}")
        stale(incremental "${session}")
      endforeach()
    endif()
  endforeach()

  remove_doomed()

  set(count 0)
  set(bytes 0)
  set(parts)
  foreach(kind deps fingerprint build incremental)
    math(EXPR count "${count} + ${count_${kind}}")
    math(EXPR bytes "${bytes} + ${bytes_${kind}}")
    math(EXPR mib "(${bytes_${kind}} + 524288) / 1048576")
    list(APPEND parts "${kind} ${count_${kind}} (${mib} MiB)")
  endforeach()
  list(JOIN parts ", " parts)
  math(EXPR mib "(${bytes} + 524288) / 1048576")
  if(sweep_dry)
    set(done "found, not removed (MITCAD_CARGO_SWEEP=dry)")
  else()
    set(done "removed")
  endif()
  message("cargo sweep of ${dir}: ${count} stale entries, ${mib} MiB, ${done} (${parts}); "
          "${units} units of the build kept")
  if(doomed_left GREATER 0)
    message("cargo sweep: ${doomed_left} entries could not be removed")
  elseif(NOT sweep_dry)
    file(WRITE "${swept_file}" "${named}")
  endif()
endfunction()

if(mode STREQUAL "build")
  set(profile)
  set(profile_folder debug)
  set(packages)
  foreach(arg IN LISTS args)
    if(arg STREQUAL "--release")
      set(profile --release)
      set(profile_folder release)
    else()
      list(APPEND packages -p "${arg}")
    endif()
  endforeach()
  # One writer of the profile's build across the hosts (mitcad#2995): the
  # check script may build the crates' tests on a cluster node, in this
  # same folder over NFS, where cargo's own lock (flock, which the node's
  # NFS client sends to the server as a POSIX lock) does not exclude a cargo
  # on the machine that serves the folder (a local flock). CMake's lock is
  # a POSIX one (fcntl) on every host, so a build of the same profile waits
  # here for the other's to end, and then finds it done. Held until this
  # process ends.
  get_filename_component(list_folder "${LIST}" DIRECTORY)
  file(MAKE_DIRECTORY "${list_folder}")
  string(TIMESTAMP step_began "%s" UTC)
  file(LOCK "${LIST}.lock" GUARD PROCESS RESULT_VARIABLE lock_status)
  if(NOT lock_status STREQUAL "0")
    message("cargo test build: no lock on ${LIST}.lock (${lock_status}); building without it")
  endif()
  cargo_jobs()
  # The linker the configure chose for the test binaries (core/CMakeLists.txt,
  # mitcad#2844), so that the log of a build says which one it timed.
  if(NOT "$ENV{RUSTFLAGS}" STREQUAL "")
    message("cargo RUSTFLAGS: $ENV{RUSTFLAGS}")
  endif()
  string(TIMESTAMP build_started "%s" UTC)
  # Cargo's messages are JSON on standard output, its progress and the
  # compilers' diagnostics go to standard error as usual. With
  # MITCAD_CARGO_MESSAGES the messages go into a file of that folder as
  # cargo prints them (cargo writes a line at a time; CMake gives the file to
  # cargo as its output), read while the build runs (mitcad#2906).
  # The units are those of cargo test --no-run: on its profile, "test"
  # (cargo build's own is "dev", which core/Cargo.toml sets apart: every
  # crate would be built anew, with full debug information and far more
  # memory), and with the examples, which --tests alone leaves out.
  if(NOT profile)
    set(profile --profile test)
  endif()
  set(build_command "${CARGO}" build ${profile} --tests --examples --keep-going
                    --manifest-path "${MANIFEST}" ${packages} --message-format json-render-diagnostics)
  file(WRITE "${LIST}" "")
  if(NOT "$ENV{MITCAD_CARGO_MESSAGES}" STREQUAL "")
    file(MAKE_DIRECTORY "$ENV{MITCAD_CARGO_MESSAGES}")
    set(messages_file "$ENV{MITCAD_CARGO_MESSAGES}/${profile_folder}.json")
    execute_process(COMMAND ${build_command} OUTPUT_FILE "${messages_file}" RESULT_VARIABLE status)
    file(READ "${messages_file}" messages)
  else()
    execute_process(COMMAND ${build_command} OUTPUT_VARIABLE messages RESULT_VARIABLE status)
  endif()
  if(NOT status EQUAL 0)
    message(FATAL_ERROR "cargo build --tests failed (${status})")
  endif()
  string(TIMESTAMP cargo_ended "%s" UTC)
  # The test binaries: the artifacts with an executable built as tests (not
  # the programs that integration tests run).
  string(REGEX MATCHALL "[^\n]*\"executable\":\"[^\n]*" artifacts "${messages}")
  set(lines)
  foreach(artifact IN LISTS artifacts)
    string(JSON test GET "${artifact}" profile test)
    if(NOT test)
      continue()
    endif()
    string(JSON id GET "${artifact}" package_id)
    string(JSON manifest GET "${artifact}" manifest_path)
    string(JSON kind GET "${artifact}" target kind 0)
    string(JSON target GET "${artifact}" target name)
    string(JSON executable GET "${artifact}" executable)
    package_name("${id}" name)
    file(TO_CMAKE_PATH "${manifest}" manifest)
    get_filename_component(folder "${manifest}" DIRECTORY)
    file(TO_CMAKE_PATH "${executable}" executable)
    list(APPEND lines "${name}\t${folder}\t${kind} ${target}\t${executable}")
  endforeach()
  list(SORT lines)
  list(LENGTH lines count)
  list(JOIN lines "\n" text)
  file(WRITE "${LIST}" "${text}\n")
  message("${count} test binaries listed in ${LIST}")
  # Still under the lock of LIST (2.12.2026, check pipeline plan R8): every
  # cargo of this folder (the build here, the doctests) takes that lock, so
  # the sweep never removes incremental sessions another build is writing
  # (bundle-dev-244's link failed on anon.*.llvm symbols missing from an
  # rlib that two compilations had written).
  string(TIMESTAMP sweep_began "%s" UTC)
  sweep(${profile_folder})
  string(TIMESTAMP step_ended "%s" UTC)
  # Where the time of a build that found everything done went (mitcad#7417).
  math(EXPR step_waited "${build_started} - ${step_began}")
  math(EXPR step_cargo "${cargo_ended} - ${build_started}")
  math(EXPR step_listed "${sweep_began} - ${cargo_ended}")
  math(EXPR step_swept "${step_ended} - ${sweep_began}")
  message("cargo test build: step times: waited ${step_waited} s for the folder, cargo ${step_cargo} s, "
          "listed in ${step_listed} s, swept in ${step_swept} s")

elseif(mode STREQUAL "doc")
  set(profile)
  set(packages)
  set(names)
  foreach(arg IN LISTS args)
    if(arg STREQUAL "--release")
      set(profile --release)
    else()
      list(APPEND names "${arg}")
    endif()
  endforeach()
  if("$ENV{MITCAD_DOCTEST_PACKAGES}" STREQUAL "none")
    message("doctests: skipped (MITCAD_DOCTEST_PACKAGES=none: a scoped check runs no documentation tests, --full runs them)")
    return()
  endif()
  if(DEFINED ENV{MITCAD_DOCTEST_PACKAGES} AND NOT "$ENV{MITCAD_DOCTEST_PACKAGES}" STREQUAL "all")
    separate_arguments(only UNIX_COMMAND "$ENV{MITCAD_DOCTEST_PACKAGES}")
    set(kept)
    foreach(name IN LISTS names)
      if(name IN_LIST only)
        list(APPEND kept "${name}")
      endif()
    endforeach()
    message("doctests: ${kept} (MITCAD_DOCTEST_PACKAGES: the packages named)")
    set(names ${kept})
  endif()
  if(NOT names)
    message("doctests: no package to test (MITCAD_DOCTEST_PACKAGES=$ENV{MITCAD_DOCTEST_PACKAGES})")
    return()
  endif()
  foreach(name IN LISTS names)
    list(APPEND packages -p "${name}")
  endforeach()
  get_filename_component(list_folder "${LIST}" DIRECTORY)
  file(MAKE_DIRECTORY "${list_folder}")
  file(LOCK "${LIST}.lock" GUARD PROCESS RESULT_VARIABLE lock_status)
  if(NOT lock_status STREQUAL "0")
    message("doctests: no lock on ${LIST}.lock (${lock_status}); testing without it")
  endif()
  execute_process(COMMAND "${CARGO}" test --doc --manifest-path "${MANIFEST}" --quiet ${profile} ${packages}
    RESULT_VARIABLE status)
  if(NOT status EQUAL 0)
    message(FATAL_ERROR "cargo test --doc failed (${status})")
  endif()

elseif(mode STREQUAL "sweep")
  # The sweep alone, of a build whose messages were saved to a file.
  list(POP_FRONT args profile_folder messages_file)
  file(READ "${messages_file}" messages)
  file(TIMESTAMP "${messages_file}" build_started "%s" UTC)
  string(TIMESTAMP sweep_start "%s" UTC)
  sweep(${profile_folder})
  string(TIMESTAMP sweep_end "%s" UTC)
  math(EXPR sweep_seconds "${sweep_end} - ${sweep_start}")
  message("cargo sweep took ${sweep_seconds} s")

elseif(mode STREQUAL "run")
  list(POP_FRONT args package)
  binaries("${package}" entries)
  # On Windows the tests' temporary folders (std::env::temp_dir and the git
  # they run) go to a folder of this run outside the system's temporary
  # folder: Storage Sense, which runs when the disk is low, deletes empty
  # folders there, also those of a git repository a test has just made
  # (refs, objects), and git then no longer sees the repository. Not in the
  # build tree: a build folder in a git checkout would put the tests'
  # folders in that repository. Each run (ctest, package and filter in this
  # build) has its own folder, as parts of a package run at the same time.
  # The ctest's name counts too (mitcad#1017): core.model.assembly and
  # core.model.assembly.workers run the same binary with the same arguments
  # (only their environment differs), and with one folder for both the run
  # that started or ended removed the folder under the other's tests.
  set(temporary)
  if(CMAKE_HOST_WIN32 AND DEFINED ENV{LOCALAPPDATA})
    file(TO_CMAKE_PATH "$ENV{LOCALAPPDATA}" local)
    string(SHA1 run_id "${LIST};${TEST_NAME};${package};${args}")
    string(SUBSTRING "${run_id}" 0 8 run_id)
    set(temporary "${local}/mitcad-tests/${run_id}")
    file(REMOVE_RECURSE "${temporary}")
    file(MAKE_DIRECTORY "${temporary}")
    file(TO_NATIVE_PATH "${temporary}" native)
    set(ENV{TMP} "${native}")
    set(ENV{TEMP} "${native}")
  endif()
  # An integration test binary holds the tests of several files
  # (tests/<group>/main.rs and its modules, mitcad#2496), which ran as
  # binaries of their own before. Each of its tests runs in a process of
  # its own, so that no test shares the process's state with another (the
  # environment, the working folder, statics set up once, the geometry
  # kernel's globals) and a crash stops only its own test: the binary
  # lists the tests the arguments select (--list), and each runs by its
  # exact name with the arguments' options, less their filters (a
  # positional filter, --skip and its filter), which the list has applied.
  set(one_args)
  set(keep_next FALSE)
  set(drop_next FALSE)
  foreach(arg IN LISTS args)
    if(drop_next)
      set(drop_next FALSE)
    elseif(keep_next)
      list(APPEND one_args "${arg}")
      set(keep_next FALSE)
    elseif(arg STREQUAL "--skip")
      set(drop_next TRUE)
    elseif(arg MATCHES "^(--test-threads|--logfile|--format|--color|--shuffle-seed|-Z)$")
      list(APPEND one_args "${arg}")
      set(keep_next TRUE)
    elseif(arg MATCHES "^-")
      list(APPEND one_args "${arg}")
    endif()
  endforeach()
  set(failed)
  foreach(entry IN LISTS entries)
    string(REPLACE "|" ";" fields "${entry}")
    list(GET fields 0 folder)
    list(GET fields 1 target)
    list(GET fields 2 binary)
    message("${target}")
    if(NOT target MATCHES "^test ")
      execute_process(COMMAND "${binary}" --quiet ${args} WORKING_DIRECTORY "${folder}" RESULT_VARIABLE status)
      if(NOT status EQUAL 0)
        list(APPEND failed "${target} (${status})")
      endif()
      continue()
    endif()
    execute_process(COMMAND "${binary}" --list --format terse ${args} WORKING_DIRECTORY "${folder}"
      OUTPUT_VARIABLE listed RESULT_VARIABLE status)
    if(NOT status EQUAL 0)
      list(APPEND failed "${target} --list (${status})")
      continue()
    endif()
    string(REGEX MATCHALL "[^\n]+: test" tests "${listed}")
    list(TRANSFORM tests REPLACE ": test$" "")
    list(LENGTH tests count)
    message("${target}: ${count} tests, each in a process of its own")
    foreach(test IN LISTS tests)
      execute_process(COMMAND "${binary}" --exact "${test}" ${one_args} WORKING_DIRECTORY "${folder}"
        RESULT_VARIABLE status)
      if(NOT status EQUAL 0)
        list(APPEND failed "${target} ${test} (${status})")
      endif()
    endforeach()
  endforeach()
  if(failed)
    list(JOIN failed ", " failed)
    message(FATAL_ERROR "failed: ${failed}")
  endif()
  if(temporary)
    file(REMOVE_RECURSE "${temporary}")
  endif()

elseif(mode STREQUAL "parts")
  list(POP_FRONT args package)
  set(filters "${args}")
  if(NOT filters)
    message(FATAL_ERROR "parts: no filters")
  endif()
  list(LENGTH filters parts)
  math(EXPR last_part "${parts} - 1")
  set(skips)
  foreach(i RANGE ${last_part})
    list(GET filters ${i} filter)
    list(APPEND skips --skip "${filter}")
    set(count_${i} 0)
  endforeach()
  set(count_rest 0)
  set(total 0)
  set(problems)
  binaries("${package}" entries)
  foreach(entry IN LISTS entries)
    string(REPLACE "|" ";" fields "${entry}")
    list(GET fields 0 folder)
    list(GET fields 1 target)
    list(GET fields 2 binary)
    list_tests("${binary}" "${folder}" all)
    set(listed)
    foreach(i RANGE ${last_part})
      list(GET filters ${i} filter)
      list_tests("${binary}" "${folder}" part "${filter}")
      list(LENGTH part n)
      math(EXPR count_${i} "${count_${i}} + ${n}")
      list(APPEND listed ${part})
    endforeach()
    list_tests("${binary}" "${folder}" rest ${skips})
    list(LENGTH rest n)
    math(EXPR count_rest "${count_rest} + ${n}")
    list(APPEND listed ${rest})
    list(LENGTH all n)
    math(EXPR total "${total} + ${n}")
    # Each test exactly once among the parts: the same lists when sorted,
    # else which tests are in no part or in several.
    list(SORT all)
    list(SORT listed)
    if(NOT all STREQUAL listed)
      foreach(test IN LISTS all)
        set(times 0)
        foreach(other IN LISTS listed)
          if(other STREQUAL test)
            math(EXPR times "${times} + 1")
          endif()
        endforeach()
        if(NOT times EQUAL 1)
          list(APPEND problems "${target}: ${test} is in ${times} parts")
        endif()
      endforeach()
    endif()
  endforeach()
  set(summary)
  foreach(i RANGE ${last_part})
    list(GET filters ${i} filter)
    list(APPEND summary "${filter} ${count_${i}}")
    if(count_${i} EQUAL 0)
      list(APPEND problems "no test matches ${filter}")
    endif()
  endforeach()
  list(APPEND summary "the rest ${count_rest}")
  list(JOIN summary ", " summary)
  message("${package}: ${total} tests; ${summary}")
  if(problems)
    list(JOIN problems "\n  " problems)
    message(FATAL_ERROR "${package}'s parts:\n  ${problems}")
  endif()

elseif(mode STREQUAL "names")
  # Every test of the binaries in LIST (of the packages given, or all), for
  # comparing two builds' tests (mitcad#2496).
  list(POP_FRONT args out)
  if(NOT out)
    message(FATAL_ERROR "names: no output file")
  endif()
  if(NOT EXISTS "${LIST}")
    message(FATAL_ERROR "${LIST} is missing: the test binaries were not built")
  endif()
  file(READ "${LIST}" text)
  string(REPLACE "\n" ";" lines "${text}")
  set(names)
  set(total 0)
  foreach(line IN LISTS lines)
    if(line STREQUAL "")
      continue()
    endif()
    string(REPLACE "\t" ";" fields "${line}")
    list(GET fields 0 package)
    list(GET fields 1 folder)
    list(GET fields 2 target)
    list(GET fields 3 binary)
    if(args AND NOT package IN_LIST args)
      continue()
    endif()
    list_tests("${binary}" "${folder}" tests)
    foreach(test IN LISTS tests)
      list(APPEND names "${package}\t${target}\t${test}")
      math(EXPR total "${total} + 1")
    endforeach()
  endforeach()
  list(SORT names)
  list(JOIN names "\n" text)
  file(WRITE "${out}" "${text}\n")
  message("${total} tests written to ${out}")

else()
  message(FATAL_ERROR "usage: cmake [-D...] -P cargo-tests.cmake -- build|doc|run|parts|names ...")
endif()
