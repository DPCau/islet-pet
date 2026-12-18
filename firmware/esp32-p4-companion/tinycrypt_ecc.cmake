# ESP-IDF 5.5.5 can fail LE Secure Connections on P4 because its TinyCrypt
# ECC port passes the wrong byte representation to the accelerator. Backport
# the TinyCrypt changes from Espressif 9fd7cb7e606 into the build directory.
find_package(Git REQUIRED)
idf_component_get_property(bt_lib bt COMPONENT_LIB)
idf_component_get_property(bt_dir bt COMPONENT_DIR)

set(ecc_copy "${CMAKE_CURRENT_BINARY_DIR}/islet_idf_ecc")
set(ecc_relative_dir "components/bt/common/tinycrypt")
set(ecc_sources port/esp_tinycrypt_port.c src/ecc.c src/ecc_dh.c src/ecc_dsa.c)
foreach(relative IN ITEMS port/esp_tinycrypt_port.h ${ecc_sources})
    configure_file("${bt_dir}/common/tinycrypt/${relative}"
                   "${ecc_copy}/${ecc_relative_dir}/${relative}" COPYONLY)
endforeach()

set(ecc_patch "${CMAKE_CURRENT_LIST_DIR}/idf-5.5.5-tinycrypt-ecc.patch")
set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${ecc_patch}")
execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env "GIT_CEILING_DIRECTORIES=${CMAKE_CURRENT_BINARY_DIR}"
            "${GIT_EXECUTABLE}" apply "${ecc_patch}"
    WORKING_DIRECTORY "${ecc_copy}"
    RESULT_VARIABLE patch_result
    ERROR_VARIABLE patch_error)
if(NOT patch_result STREQUAL "0")
    message(FATAL_ERROR "Unable to backport the ESP-IDF 5.5.5 TinyCrypt ECC fix: ${patch_error}")
endif()

get_target_property(bt_sources ${bt_lib} SOURCES)
foreach(relative IN LISTS ecc_sources)
    set(original "${bt_dir}/common/tinycrypt/${relative}")
    if(NOT original IN_LIST bt_sources)
        message(FATAL_ERROR "Expected TinyCrypt source not in bt target: ${original}")
    endif()
    list(REMOVE_ITEM bt_sources "${original}")
    list(APPEND bt_sources "${ecc_copy}/${ecc_relative_dir}/${relative}")
endforeach()
set_property(TARGET ${bt_lib} PROPERTY SOURCES "${bt_sources}")
target_include_directories(${bt_lib} BEFORE PRIVATE "${ecc_copy}/${ecc_relative_dir}/port")
