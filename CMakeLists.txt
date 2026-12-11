cmake_minimum_required(VERSION 3.22)
project(luch-obs VERSION 0.1.1 LANGUAGES C)

include(GNUInstallDirs)
find_package(libobs REQUIRED)
find_package(Threads REQUIRED)
find_package(PkgConfig REQUIRED)
# FFmpeg: the system's, or (LUCH_FFMPEG_STATIC, for releases) a static build cut down to the decoders used, linked
# into the module and hidden in it: each distribution ships another libavcodec (Ubuntu 24.04 .60, Fedora and ALT .61
# or .62, Arch .62), and a module built against one would not load where another is.
option(LUCH_FFMPEG_STATIC "Link FFmpeg statically (PKG_CONFIG_PATH at its static build)" OFF)
pkg_check_modules(FFMPEG REQUIRED libavcodec libavutil)

# The receiver core (core/, Rust): built by cargo as a static library and linked into the module.
set(LUCH_CORE_MANIFEST "${CMAKE_CURRENT_SOURCE_DIR}/core/Cargo.toml" CACHE FILEPATH "core/Cargo.toml to build")
set(LUCH_CARGO "cargo" CACHE STRING "cargo")
set(LUCH_CARGO_PROFILE "release" CACHE STRING "The cargo profile the core is built with (release, dev, ...)")
set(LUCH_CARGO_FLAGS "--locked" CACHE STRING "Extra cargo build arguments (;-separated)")
set(LUCH_CORE_TARGET_DIR "${CMAKE_CURRENT_BINARY_DIR}/cargo")
# cargo puts the dev profile's output in debug/, every other in a directory of its name.
if(LUCH_CARGO_PROFILE STREQUAL "dev")
  set(LUCH_CORE_PROFILE_DIR "debug")
else()
  set(LUCH_CORE_PROFILE_DIR "${LUCH_CARGO_PROFILE}")
endif()
set(LUCH_CORE_LIB "${LUCH_CORE_TARGET_DIR}/${LUCH_CORE_PROFILE_DIR}/libluch_obs_core.a")
get_filename_component(LUCH_CORE_DIR "${LUCH_CORE_MANIFEST}" DIRECTORY)
file(GLOB_RECURSE LUCH_CORE_SOURCES CONFIGURE_DEPENDS "${LUCH_CORE_DIR}/src/*.rs")
add_custom_command(
  OUTPUT "${LUCH_CORE_LIB}"
  COMMAND ${LUCH_CARGO} build --lib --profile ${LUCH_CARGO_PROFILE} ${LUCH_CARGO_FLAGS} --manifest-path
          "${LUCH_CORE_MANIFEST}" --target-dir "${LUCH_CORE_TARGET_DIR}"
  DEPENDS ${LUCH_CORE_SOURCES} "${LUCH_CORE_MANIFEST}" "${LUCH_CORE_DIR}/Cargo.lock"
  COMMENT "Building the receiver core (cargo)"
  USES_TERMINAL VERBATIM)
add_custom_target(luch-core DEPENDS "${LUCH_CORE_LIB}")
add_library(luch_core STATIC IMPORTED)
set_target_properties(luch_core PROPERTIES IMPORTED_LOCATION "${LUCH_CORE_LIB}")
add_dependencies(luch_core luch-core)

add_library(luch-receiver MODULE src/plugin-main.c src/luch-source.c src/decode.c)
target_include_directories(luch-receiver PRIVATE core/include)
if(LUCH_FFMPEG_STATIC)
  target_include_directories(luch-receiver PRIVATE ${FFMPEG_STATIC_INCLUDE_DIRS})
  target_link_directories(luch-receiver PRIVATE ${FFMPEG_STATIC_LIBRARY_DIRS})
  set(LUCH_FFMPEG_LIBS ${FFMPEG_STATIC_LIBRARIES})
  # Its symbols stay inside the module, never in place of the libavcodec libobs itself loads.
  target_link_options(luch-receiver PRIVATE "-Wl,--exclude-libs,ALL")
else()
  target_include_directories(luch-receiver PRIVATE ${FFMPEG_INCLUDE_DIRS})
  target_link_directories(luch-receiver PRIVATE ${FFMPEG_LIBRARY_DIRS})
  set(LUCH_FFMPEG_LIBS ${FFMPEG_LIBRARIES})
endif()
target_compile_options(luch-receiver PRIVATE -Wall -Wextra -Wno-unused-parameter)
# What the Rust standard library needs from the system (rustc --print native-static-libs).
target_link_libraries(luch-receiver PRIVATE OBS::libobs ${LUCH_FFMPEG_LIBS} luch_core Threads::Threads ${CMAKE_DL_LIBS} m rt
                                       util)
target_link_options(luch-receiver PRIVATE "-Wl,--version-script=${CMAKE_CURRENT_SOURCE_DIR}/src/exports.map"
                    "-Wl,--no-undefined")
set_target_properties(luch-receiver PROPERTIES PREFIX "")

install(TARGETS luch-receiver LIBRARY DESTINATION "${CMAKE_INSTALL_LIBDIR}/obs-plugins")
install(DIRECTORY data/ DESTINATION "${CMAKE_INSTALL_DATADIR}/obs/obs-plugins/luch-receiver")

option(LUCH_SMOKE "Build the libobs smoke test (tests/smoke)" OFF)
if(LUCH_SMOKE)
  find_package(X11 REQUIRED)
  add_executable(luch-receiver-smoke tests/smoke/smoke.c)
  target_link_libraries(luch-receiver-smoke PRIVATE OBS::libobs X11::X11 Threads::Threads)
endif()
