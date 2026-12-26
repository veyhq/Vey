cmake_minimum_required(VERSION 3.22.1)
project(vey_fasttube LANGUAGES C)

set(CMAKE_C_STANDARD 11)
set(CMAKE_C_STANDARD_REQUIRED ON)

get_filename_component(VEY_ROOT "${CMAKE_CURRENT_SOURCE_DIR}/../../../../.." ABSOLUTE)
get_filename_component(VEY_C_ROOT "${VEY_ROOT}/.." ABSOLUTE)

# 1. zlib (required by vey-fw http)
set(ZLIB_BUILD_SHARED OFF CACHE BOOL "" FORCE)
set(ZLIB_BUILD_STATIC ON CACHE BOOL "" FORCE)
set(ZLIB_BUILD_TESTING OFF CACHE BOOL "" FORCE)
set(ZLIB_INSTALL OFF CACHE BOOL "" FORCE)
add_subdirectory("${VEY_ROOT}/third_party/zlib" zlib_build)
set_target_properties(zlibstatic PROPERTIES POSITION_INDEPENDENT_CODE ON)
if(NOT TARGET ZLIB::ZLIB)
    add_library(ZLIB::ZLIB ALIAS zlibstatic)
endif()

# 2. yyjson
add_library(yyjson STATIC
    "${VEY_ROOT}/third_party/yyjson/src/yyjson.c"
)
target_include_directories(yyjson PUBLIC
    "${VEY_ROOT}/third_party/yyjson/src"
)
set_target_properties(yyjson PROPERTIES POSITION_INDEPENDENT_CODE ON)

# 3. QuickJS-ng (in-process JS engine for sig/n deciphering)
add_library(qjs STATIC
    "${VEY_ROOT}/third_party/quickjs-ng/cutils.c"
    "${VEY_ROOT}/third_party/quickjs-ng/libbf.c"
    "${VEY_ROOT}/third_party/quickjs-ng/libregexp.c"
    "${VEY_ROOT}/third_party/quickjs-ng/libunicode.c"
    "${VEY_ROOT}/third_party/quickjs-ng/quickjs.c"
)
target_compile_definitions(qjs PRIVATE _GNU_SOURCE)
target_compile_options(qjs PRIVATE
    -O2 -funsigned-char -Wno-unused-parameter -Wno-sign-compare
    -Wno-missing-field-initializers -Wno-implicit-fallthrough
)
target_include_directories(qjs PUBLIC
    "${VEY_ROOT}/third_party/quickjs-ng"
)
target_link_libraries(qjs PUBLIC m dl)
set_target_properties(qjs PROPERTIES POSITION_INDEPENDENT_CODE ON)

# 3. vey-fw + fast-tube + JNI bridge
add_library(vey_fasttube SHARED
    fasttube_jni.c
    "${VEY_C_ROOT}/vey-fw/src/mem.c"
    "${VEY_C_ROOT}/vey-fw/src/map.c"
    "${VEY_C_ROOT}/vey-fw/src/thread.c"
    "${VEY_C_ROOT}/vey-fw/src/crypto.c"
    "${VEY_C_ROOT}/vey-fw/src/json.c"
    "${VEY_C_ROOT}/vey-fw/src/log.c"
    "${VEY_C_ROOT}/vey-fw/src/fs.c"
    "${VEY_C_ROOT}/vey-fw/src/http.c"
    "${VEY_C_ROOT}/vey-fw/src/js.c"
    "${VEY_C_ROOT}/fast-tube/libs/core/src/core.c"
    "${VEY_C_ROOT}/fast-tube/libs/innertube/src/client.c"
    "${VEY_C_ROOT}/fast-tube/libs/innertube/src/parse.c"
    "${VEY_C_ROOT}/fast-tube/libs/remux/src/remux.c"
    "${VEY_C_ROOT}/fast-tube/libs/sabr/src/sabr.c"
    "${VEY_C_ROOT}/fast-tube/libs/sabr/src/solver.c"
    "${VEY_C_ROOT}/fast-tube/libs/sabr/src/session.c"
    "${VEY_C_ROOT}/fast-tube/libs/sabr/src/botguard.c"
    "${VEY_C_ROOT}/fast-tube/libs/ytm/src/ytm.c"
    "${VEY_C_ROOT}/fast-tube/libs/ffi/src/ffi.c"
)

target_compile_definitions(vey_fasttube PRIVATE
    VEY_FW_WITH_ZLIB=1
    VEY_FW_WITH_JS=1
    _DEFAULT_SOURCE
    _POSIX_C_SOURCE=200809L
)

target_compile_options(vey_fasttube PRIVATE
    -O2 -std=c11 -Wall -Wextra -Wno-unused-parameter
)

target_include_directories(vey_fasttube PRIVATE
    "${VEY_C_ROOT}/vey-fw/include"
    "${VEY_C_ROOT}/fast-tube/libs/core/include"
    "${VEY_C_ROOT}/fast-tube/libs/innertube/include"
    "${VEY_C_ROOT}/fast-tube/libs/remux/include"
    "${VEY_C_ROOT}/fast-tube/libs/sabr/include"
    "${VEY_C_ROOT}/fast-tube/libs/ytm/include"
    "${VEY_C_ROOT}/fast-tube/libs/ffi/include"
)

target_link_libraries(vey_fasttube PRIVATE
    yyjson
    qjs
    zlibstatic
    m
    dl
    log
    android
)

# Keep the native library load segments valid on Android devices with 16 KiB pages.
target_link_options(vey_fasttube PRIVATE "-Wl,-z,max-page-size=16384")
