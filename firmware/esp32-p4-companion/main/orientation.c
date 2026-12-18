#include "orientation.h"

#include <stdint.h>

#include "esp_log.h"
#include "nvs.h"
#include "nvs_flash.h"

static const char *TAG = "screen_orientation";

#define ORIENTATION_NAMESPACE "islet_config"
#define ORIENTATION_KEY       "orientation"

static bool s_nvs_ready;

static bool orientation_is_valid(screen_orientation_t orientation)
{
    return orientation == SCREEN_ORIENTATION_PORTRAIT ||
           orientation == SCREEN_ORIENTATION_LANDSCAPE;
}

esp_err_t screen_orientation_init(void)
{
    const esp_err_t err = nvs_flash_init();
    if (err != ESP_OK) {
        s_nvs_ready = false;
        ESP_LOGW(TAG, "NVS unavailable (%s); orientation stays portrait and cannot be saved",
                 esp_err_to_name(err));
        return err;
    }

    s_nvs_ready = true;
    return ESP_OK;
}

screen_orientation_t screen_orientation_load(void)
{
    if (!s_nvs_ready) {
        return SCREEN_ORIENTATION_PORTRAIT;
    }

    nvs_handle_t handle;
    esp_err_t err = nvs_open(ORIENTATION_NAMESPACE, NVS_READONLY, &handle);
    if (err == ESP_ERR_NVS_NOT_FOUND) {
        return SCREEN_ORIENTATION_PORTRAIT;
    }
    if (err != ESP_OK) {
        ESP_LOGW(TAG, "Could not open orientation storage (%s); using portrait",
                 esp_err_to_name(err));
        return SCREEN_ORIENTATION_PORTRAIT;
    }

    uint8_t value = 0;
    err = nvs_get_u8(handle, ORIENTATION_KEY, &value);
    nvs_close(handle);

    if (err == ESP_ERR_NVS_NOT_FOUND) {
        return SCREEN_ORIENTATION_PORTRAIT;
    }
    if (err != ESP_OK) {
        ESP_LOGW(TAG, "Could not read orientation (%s); using portrait", esp_err_to_name(err));
        return SCREEN_ORIENTATION_PORTRAIT;
    }

    const screen_orientation_t orientation = (screen_orientation_t)value;
    if (!orientation_is_valid(orientation)) {
        ESP_LOGW(TAG, "Invalid stored orientation %u; using portrait", (unsigned)value);
        return SCREEN_ORIENTATION_PORTRAIT;
    }
    return orientation;
}

bool screen_orientation_save(screen_orientation_t orientation)
{
    if (!orientation_is_valid(orientation)) {
        return false;
    }
    if (!s_nvs_ready) {
        ESP_LOGW(TAG, "NVS is unavailable; orientation was not saved");
        return false;
    }

    nvs_handle_t handle;
    esp_err_t err = nvs_open(ORIENTATION_NAMESPACE, NVS_READWRITE, &handle);
    if (err != ESP_OK) {
        ESP_LOGW(TAG, "Could not open orientation storage (%s)", esp_err_to_name(err));
        return false;
    }

    err = nvs_set_u8(handle, ORIENTATION_KEY, (uint8_t)orientation);
    if (err == ESP_OK) {
        err = nvs_commit(handle);
    }
    nvs_close(handle);

    if (err != ESP_OK) {
        ESP_LOGW(TAG, "Could not commit orientation (%s)", esp_err_to_name(err));
        return false;
    }
    return true;
}
