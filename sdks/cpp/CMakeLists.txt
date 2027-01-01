cmake_minimum_required(VERSION 3.16)
project(LocalIntelligence LANGUAGES CXX)

set(LI_NATIVE_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../../rust/target/debug/native"
    CACHE PATH "Directory containing the Rust ffi build")
set(native "${LI_NATIVE_DIR}/${CMAKE_SHARED_LIBRARY_PREFIX}local_intelligence_sdk${CMAKE_SHARED_LIBRARY_SUFFIX}")
if(NOT EXISTS "${native}")
    message(FATAL_ERROR "Run rust/sdk/build.sh ffi or set LI_NATIVE_DIR to a built SDK directory")
endif()
if(APPLE AND EXISTS "${LI_NATIVE_DIR}/liblocal_intelligence_sdk.tbd")
    set(native "${LI_NATIVE_DIR}/liblocal_intelligence_sdk.tbd")
endif()
add_library(LocalIntelligence::SDK SHARED IMPORTED GLOBAL)
set_target_properties(LocalIntelligence::SDK PROPERTIES
    IMPORTED_LOCATION "${native}"
    INTERFACE_INCLUDE_DIRECTORIES "${CMAKE_CURRENT_SOURCE_DIR}/include"
    INTERFACE_COMPILE_FEATURES cxx_std_17)
if(WIN32)
    set_property(TARGET LocalIntelligence::SDK PROPERTY
        IMPORTED_IMPLIB "${LI_NATIVE_DIR}/local_intelligence_sdk.dll.lib")
endif()
if(APPLE)
    set_property(TARGET LocalIntelligence::SDK PROPERTY
        IMPORTED_SONAME "@rpath/liblocal_intelligence_sdk.dylib")
endif()
