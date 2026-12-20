idf_component_register(
    SRCS
        "main.c"
        "companion_content.c"
        "companion_tasks.c"
        "companion_ota.c"
        "companion_presentation.c"
        "companion_secure.c"
        "device_frames.c"
        "device_receiver.c"
        "device_snapshot.c"
        "orientation.c"
        "board_waveshare_p4_43.c"
        "touch_self_test.c"
        "ble_server.c"
        "lv_font_islet_sc_20.c"
        "lv_font_islet_sc_28.c"
    INCLUDE_DIRS "."
    PRIV_REQUIRES bt nvs_flash mbedtls esp_partition bootloader_support espressif__zlib
)

if(CONFIG_ISLET_SNAPSHOT_PREVIEW)
    target_sources(${COMPONENT_LIB} PRIVATE "snapshot_demo.c")
endif()
