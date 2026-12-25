cmake_minimum_required(VERSION 3.22)
project(tipiti_engine LANGUAGES C CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_POSITION_INDEPENDENT_CODE ON)

option(TIPITI_BUILD_TOOLS "Build the desktop CLI and tests" ON)
option(TIPITI_BUILD_JNI "Build the Android JNI library" OFF)

# The speech runtime, pinned as a submodule (see docs/motor.md).
set(TRANSCRIBE_BUILD_TESTS OFF CACHE BOOL "" FORCE)
set(TRANSCRIBE_BUILD_EXAMPLES OFF CACHE BOOL "" FORCE)
set(TRANSCRIBE_BUILD_TOOLS OFF CACHE BOOL "" FORCE)
set(TRANSCRIBE_BUILD_SHARED OFF CACHE BOOL "" FORCE)
set(TRANSCRIBE_INSTALL OFF CACHE BOOL "" FORCE)
add_subdirectory(${CMAKE_CURRENT_SOURCE_DIR}/../third_party/transcribe.cpp transcribe EXCLUDE_FROM_ALL)
# Upstream's src/CMakeLists.txt points at ${CMAKE_SOURCE_DIR}/include, which is
# wrong when it is not the top-level project. Add the real path here instead of
# patching the pinned submodule.
target_include_directories(transcribe PUBLIC ${CMAKE_CURRENT_SOURCE_DIR}/../third_party/transcribe.cpp/include)

add_library(tipiti_plan STATIC src/plan.cpp)
target_include_directories(tipiti_plan PUBLIC src)

add_library(tipiti_engine STATIC src/engine.cpp)
target_include_directories(tipiti_engine PUBLIC include)
target_link_libraries(tipiti_engine PUBLIC tipiti_plan transcribe)

if(TIPITI_BUILD_TOOLS)
  enable_testing()
  add_executable(test_plan tests/test_plan.cpp)
  target_link_libraries(test_plan PRIVATE tipiti_plan)
  add_test(NAME plan COMMAND test_plan)

  add_executable(tipiti-engine tools/cli.cpp)
  target_include_directories(tipiti-engine PRIVATE ${CMAKE_CURRENT_SOURCE_DIR}/../third_party/transcribe.cpp/examples/common)
  target_link_libraries(tipiti-engine PRIVATE tipiti_engine)
endif()

if(TIPITI_BUILD_JNI)
  add_library(tipiti_jni SHARED jni/tipiti_jni.cpp)
  target_link_libraries(tipiti_jni PRIVATE tipiti_engine log)
  target_link_options(tipiti_jni PRIVATE "-Wl,-z,max-page-size=16384")
endif()
