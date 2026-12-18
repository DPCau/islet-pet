cmake_minimum_required(VERSION 3.16)
set(IDF_TARGET esp32p4)
set(ENV{ESP_IDF_VERSION} "5.5")
include($ENV{IDF_PATH}/tools/cmake/project.cmake)
project(islet_p4_companion)

# Hosted 1.4.7 is pinned. Keep the registry source intact and replace three
# reviewed units in the build tree: expose transport failures as errors, keep
# C6 EN released after its reset pulse, and stop a failed SDIO read from
# panicking the display firmware. See hosted_guard.cmake.
include(${CMAKE_CURRENT_LIST_DIR}/hosted_guard.cmake)

if("$ENV{IDF_VERSION}" VERSION_EQUAL "5.5.5" AND CONFIG_BT_SMP_CRYPTO_STACK_TINYCRYPT)
    include("${CMAKE_CURRENT_LIST_DIR}/tinycrypt_ecc.cmake")
endif()
