idf_component_get_property(hosted_lib espressif__esp_hosted COMPONENT_LIB)
idf_component_get_property(hosted_dir espressif__esp_hosted COMPONENT_DIR)

# The normal Hosted constructor runs ESP_ERROR_CHECK during C startup, before
# the UI exists. islet_ble_server_start() owns that initialization instead.
get_target_property(hosted_sources ${hosted_lib} SOURCES)
set(unfiltered_sources "${hosted_sources}")
list(FILTER hosted_sources EXCLUDE REGEX "(^|/)esp_hosted_host_init\\.c$")
if(hosted_sources STREQUAL unfiltered_sources)
    message(FATAL_ERROR "Expected Hosted constructor not found")
endif()
set_property(TARGET ${hosted_lib} PROPERTY SOURCES "${hosted_sources}")

function(use_hosted_source relative)
    set(original "${hosted_dir}/${relative}")
    set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${original}")
    file(READ "${original}" source)
    set(pair_count ${ARGC})
    set(index 1)
    while(index LESS pair_count)
        set(before "${ARGV${index}}")
        math(EXPR index "${index} + 1")
        set(after "${ARGV${index}}")
        math(EXPR index "${index} + 1")
        string(FIND "${source}" "${before}" offset)
        if(offset EQUAL -1)
            message(FATAL_ERROR "Expected Hosted 1.4.7 code not found in ${relative}")
        endif()
        string(REPLACE "${before}" "${after}" source "${source}")
    endwhile()
    set(copy "${CMAKE_CURRENT_BINARY_DIR}/islet_hosted_guard/${relative}")
    file(WRITE "${copy}" "${source}")
    get_target_property(sources ${hosted_lib} SOURCES)
    if(NOT original IN_LIST sources)
        message(FATAL_ERROR "Expected Hosted source not in target: ${original}")
    endif()
    list(REMOVE_ITEM sources "${original}")
    list(APPEND sources "${copy}")
    set_property(TARGET ${hosted_lib} PROPERTY SOURCES "${sources}")
endfunction()

# On the Waveshare 4.3 schematic, GPIO54 directly drives C6 CHIP_PU (EN):
# low resets, high runs. Hosted 1.4.7's H_RESET_ACTIVE_HIGH is always defined
# and tested with #ifdef, so its ACTIVE/INACTIVE names do not reliably follow
# the Kconfig choice. Use explicit electrical levels on this board.
use_hosted_source(host/drivers/transport/transport_drv.c
    "\tg_h.funcs->_h_write_gpio(reset_pin.port, reset_pin.pin, H_RESET_VAL_ACTIVE);\n\tg_h.funcs->_h_msleep(50);\n\tg_h.funcs->_h_write_gpio(reset_pin.port, reset_pin.pin, H_RESET_VAL_INACTIVE);\n\tg_h.funcs->_h_msleep(50);\n\tg_h.funcs->_h_write_gpio(reset_pin.port, reset_pin.pin, H_RESET_VAL_ACTIVE);"
    "\tg_h.funcs->_h_write_gpio(reset_pin.port, reset_pin.pin, H_GPIO_LOW);\n\tg_h.funcs->_h_msleep(50);\n\tg_h.funcs->_h_write_gpio(reset_pin.port, reset_pin.pin, H_GPIO_HIGH);"
    "retry_slave_connection < MAX_RETRY_TRANSPORT_ACTIVE" "retry_slave_connection < 10"
    "\t\t\t\tif (retry_slave_connection%10==0) {\n\t\t\t\t\tESP_LOGE(TAG, \"Not able to connect with ESP-Hosted slave device\");\n\t\t\t\t\treset_slave();\n\t\t\t\t}" "")

# A failed SDIO card initialization used to return from the read task, which
# makes FreeRTOS abort and hides the error. Park that task so the bounded
# reconfigure call returns to the BLE task and it can show 蓝牙不可用.
use_hosted_source(host/drivers/transport/sdio/sdio_drv.c
    "\t\tESP_LOGE(TAG, \"sdio card init failed\");\n\t\treturn;" "\t\tESP_LOGE(TAG, \"sdio card init failed\");\n\t\tfor (;;) { vTaskDelay(pdMS_TO_TICKS(1000)); }")

# esp_hosted_slave_reset() returns esp_hosted_reconfigure()'s status, but the
# helper wrapped transport_drv_reconfigure() in ESP_ERROR_CHECK. Propagate the
# bounded failure instead of aborting before islet_ble_server_start() can show
# its error state.
use_hosted_source(host/api/src/esp_hosted_api.c
    "\tESP_ERROR_CHECK(transport_drv_reconfigure());\n\treturn ESP_OK;\n}\n\nesp_err_t esp_hosted_reinit(void)"
    "\tconst esp_err_t err = transport_drv_reconfigure();\n\tif (err != ESP_OK) {\n\t\treturn err;\n\t}\n\treturn ESP_OK;\n}\n\nesp_err_t esp_hosted_reinit(void)")
