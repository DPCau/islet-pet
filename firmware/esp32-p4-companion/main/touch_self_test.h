#pragma once

#include <stdbool.h>
#include <stdint.h>
#include <stddef.h>
#include "orientation.h"
#include "device_snapshot.h"

typedef enum {
    ISLET_UI_LINK_STARTING,
    ISLET_UI_LINK_ADVERTISING,
    ISLET_UI_LINK_CONNECTED,
    ISLET_UI_LINK_PAIRING,
    ISLET_UI_LINK_SECURED,
    ISLET_UI_LINK_READY,
    ISLET_UI_LINK_ERROR,
    ISLET_UI_LINK_CONFIRM_DEVICE,
    ISLET_UI_LINK_TRUSTED,
    ISLET_UI_LINK_SECURE_FAILED,
    ISLET_UI_LINK_DISABLED,
} islet_ui_link_t;

/* Build the companion UI with self-test and preview as settings tools.
 * Caller must hold the LVGL lock. */
void islet_ui_create(bool radio_enabled, screen_orientation_t orientation);

/* Update the home status from the real BLE state. Caller must hold the LVGL
 * lock. passkey is displayed only while link is ISLET_UI_LINK_PAIRING. */
void islet_ui_set_link(islet_ui_link_t link, uint32_t passkey);

/* Apply a received snapshot to the home screen. Caller must hold the LVGL
 * lock. Returns false without changing the screen for an invalid mood or
 * before the UI exists. */
bool islet_ui_apply_snapshot(const islet_snapshot_t *snapshot);

bool islet_ui_companion_message(uint8_t type, const uint8_t *data, size_t size);
