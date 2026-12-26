if(VEY_BRIDGE_SHARED)
  add_library(vey_bridge SHARED src/vey_bridge.c)
else()
  add_library(vey_bridge STATIC src/vey_bridge.c)
endif()
add_library(vey::bridge ALIAS vey_bridge)
target_include_directories(vey_bridge PUBLIC
  $<BUILD_INTERFACE:${CMAKE_CURRENT_SOURCE_DIR}/include>
)
target_link_libraries(vey_bridge PUBLIC
  yt_ffi
  lrc_pipeline
  fastopus
  vey_fw
)
if(VEY_BRIDGE_SHARED)
  target_compile_definitions(vey_bridge PRIVATE VEY_BRIDGE_SHARED VEY_BRIDGE_EXPORTS)
  target_compile_definitions(vey_bridge PUBLIC VEY_BRIDGE_SHARED)
  set_target_properties(vey_bridge PROPERTIES POSITION_INDEPENDENT_CODE ON)
endif()
vey_apply_c_flags(vey_bridge)

if(NOT VEY_BRIDGE_SHARED)
  add_library(vey_bridge_dll SHARED src/vey_bridge.c)
  add_library(vey::bridge_dll ALIAS vey_bridge_dll)
  target_include_directories(vey_bridge_dll PUBLIC
    $<BUILD_INTERFACE:${CMAKE_CURRENT_SOURCE_DIR}/include>
  )
  target_link_libraries(vey_bridge_dll PRIVATE
    yt_ffi
    lrc_pipeline
    fastopus
    vey_fw
  )
  target_compile_definitions(vey_bridge_dll PRIVATE VEY_BRIDGE_SHARED VEY_BRIDGE_EXPORTS)
  set_target_properties(vey_bridge_dll PROPERTIES
    OUTPUT_NAME "vey_bridge_dll"
    POSITION_INDEPENDENT_CODE ON
  )
  vey_apply_c_flags(vey_bridge_dll)
endif()

if(VEY_C_TESTS)
  add_executable(test_vey_bridge tests/test_bridge.c)
  target_link_libraries(test_vey_bridge PRIVATE vey_bridge)
  add_test(NAME test_vey_bridge COMMAND test_vey_bridge)
endif()
