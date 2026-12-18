#include "ble_server.h"

#include <inttypes.h>
#include <stdatomic.h>
#include "companion_secure.h"
#include "nvs.h"
#include "esp_system.h"
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#include "board.h"
#include "device_frames.h"
#include "device_receiver.h"
#include "esp_bt_device.h"
#include "esp_bt_main.h"
#include "esp_gap_ble_api.h"
#include "esp_gatt_common_api.h"
#include "esp_gatt_defs.h"
#include "esp_gatts_api.h"
#include "esp_hosted.h"
#include "esp_hosted_bt.h"
#include "esp_log.h"
#include "esp_random.h"
#include "freertos/FreeRTOS.h"
#include "freertos/semphr.h"
#include "freertos/task.h"
#include "touch_self_test.h"

static const char *TAG = "islet_ble";

#define ISLET_BLE_APP_ID 0
#define ISLET_BLE_ATTR_COUNT 14
#define ISLET_BLE_INVALID_CONN UINT16_MAX
#define ISLET_BLE_LOCAL_MTU 512

/* The UUID strings are stored least-significant octet first on air. */
static const uint8_t k_service_uuid[16] = {
    0x45, 0xea, 0xc6, 0xe5, 0x04, 0x32, 0xe1, 0xa3,
    0x17, 0x4d, 0x61, 0xcb, 0xe0, 0x3a, 0xb1, 0x8a,
};
static const uint8_t k_write_uuid[16] = {
    0x45, 0xea, 0xc6, 0xe5, 0x04, 0x32, 0xe1, 0xa3,
    0x17, 0x4d, 0x61, 0xcb, 0xe1, 0x3a, 0xb1, 0x8a,
};
static const uint8_t k_indicate_uuid[16] = {
    0x45, 0xea, 0xc6, 0xe5, 0x04, 0x32, 0xe1, 0xa3,
    0x17, 0x4d, 0x61, 0xcb, 0xe2, 0x3a, 0xb1, 0x8a,
};

static const uint8_t k_capability_uuid[16] = {
    0x45, 0xea, 0xc6, 0xe5, 0x04, 0x32, 0xe1, 0xa3,
    0x17, 0x4d, 0x61, 0xcb, 0xe3, 0x3a, 0xb1, 0x8a,
};

/* Complete primary service advertisement. The 31-byte advertising payload
 * carries only flags and service UUID; the name is in the scan response. */
static uint8_t s_adv_data[] = {
    0x02, ESP_BLE_AD_TYPE_FLAG, ESP_BLE_ADV_FLAG_GEN_DISC | ESP_BLE_ADV_FLAG_BREDR_NOT_SPT,
    0x11, ESP_BLE_AD_TYPE_128SRV_CMPL,
    0x45, 0xea, 0xc6, 0xe5, 0x04, 0x32, 0xe1, 0xa3,
    0x17, 0x4d, 0x61, 0xcb, 0xe0, 0x3a, 0xb1, 0x8a,
};
static uint8_t s_scan_rsp_data[] = {
    0x0a, ESP_BLE_AD_TYPE_NAME_CMPL, 'I', 's', 'l', 'e', 't', ' ', 'P', 'e', 't',
};

static esp_ble_adv_params_t s_adv_params = {
    .adv_int_min = 0x00a0,
    .adv_int_max = 0x00a0,
    .adv_type = ADV_TYPE_IND,
    .own_addr_type = BLE_ADDR_TYPE_PUBLIC,
    .channel_map = ADV_CHNL_ALL,
    .adv_filter_policy = ADV_FILTER_ALLOW_SCAN_ANY_CON_ANY,
};

static esp_gatt_if_t s_gatts_if;
static uint16_t s_service_handle;
static uint16_t s_write_handle;
static uint16_t s_indicate_handle;
static uint16_t s_cccd_handle;
static atomic_bool s_secure;
static atomic_uint s_generation;
static atomic_int s_tls_status;
static atomic_uint s_pairing_started;
static bool s_probe_pending;
static SemaphoreHandle_t s_tls_confirm;
static atomic_uint_least16_t s_conn_id = ISLET_BLE_INVALID_CONN;
static atomic_uint_least16_t s_mtu = 23;
static uint8_t s_remote_bda[6];

static atomic_bool s_connected;
static bool s_encrypted_authenticated;
static atomic_bool s_subscribed;
static bool s_gatt_ready;
static bool s_adv_data_ready;
static bool s_scan_rsp_ready;
static bool s_advertising;
static bool s_congested;
static atomic_uint s_passkey;
static islet_device_rx_t s_rx;

typedef struct {
    bool active;
    bool waiting_confirm;
    uint8_t payload[ISLET_SNAPSHOT_ACK_MAX_BYTES];
    uint8_t value[ISLET_FRAME_MAX_VALUE];
    size_t length;
    size_t value_limit;
    uint32_t transfer_id;
    uint8_t count;
    uint8_t next;
} ack_tx_t;

static ack_tx_t s_ack;

static void show_link(islet_ui_link_t link, uint32_t passkey)
{
    if (board_display_lock()) {
        islet_ui_set_link(link, passkey);
        board_display_unlock();
    }
}

static void fail_link(const char *where, esp_err_t err)
{
    ESP_LOGE(TAG, "%s failed: %s", where, esp_err_to_name(err));
    show_link(ISLET_UI_LINK_ERROR, 0);
}

static bool apply_snapshot(void *context, const islet_snapshot_t *snapshot)
{
    (void)context;
    if (!board_display_lock()) {
        return false;
    }
    const bool applied = islet_ui_apply_snapshot(snapshot);
    board_display_unlock();
    if (applied) {
        ESP_LOGI(TAG, "Snapshot applied: revision=%" PRIu64 " mood=%u",
                 snapshot->revision, (unsigned)snapshot->mood);
    }
    return applied;
}

static void ack_cancel(void)
{
    s_ack.active = false;
    s_ack.waiting_confirm = false;
    s_ack.next = 0;
}

static void send_ack_next(void)
{
    if (!s_ack.active || s_ack.waiting_confirm || s_congested ||
        !s_connected || !s_encrypted_authenticated || !s_subscribed ||
        s_conn_id == ISLET_BLE_INVALID_CONN || s_ack.next >= s_ack.count) {
        return;
    }
    const size_t length = islet_frame_encode(
        s_ack.payload, s_ack.length, s_ack.transfer_id, s_ack.value_limit,
        s_ack.next, s_ack.value, sizeof(s_ack.value));
    if (length == 0 || length > s_ack.value_limit) {
        ESP_LOGE(TAG, "Could not encode ACK fragment");
        ack_cancel();
        return;
    }
    const esp_err_t err = esp_ble_gatts_send_indicate(
        s_gatts_if, s_conn_id, s_indicate_handle, (uint16_t)length,
        s_ack.value, true);
    if (err != ESP_OK) {
        ESP_LOGW(TAG, "ACK indication could not be queued: %s", esp_err_to_name(err));
        ack_cancel();
        return;
    }
    s_ack.waiting_confirm = true;
    s_ack.next++;
}

static void start_ack(const islet_device_ack_t *ack)
{
    ack_cancel();
    if (ack->length == 0 || ack->length > sizeof(s_ack.payload)) {
        return;
    }
    memcpy(s_ack.payload, ack->payload, ack->length);
    s_ack.length = ack->length;
    s_ack.value_limit = s_rx.value_limit;
    s_ack.count = islet_frame_count(s_ack.length, s_ack.value_limit);
    s_ack.transfer_id++;
    if (s_ack.transfer_id == 0) {
        s_ack.transfer_id = 1;
    }
    if (s_ack.count == 0) {
        return;
    }
    s_ack.active = true;
    send_ack_next();
}

static int write_tls(uint32_t generation, const uint8_t *data, size_t size)
{
    if (generation != atomic_load(&s_generation) || !s_secure || !s_connected || !s_subscribed) return -1;
    size_t limit = s_mtu > 23 ? (size_t)s_mtu - 3 : 20;
    if (limit > ISLET_FRAME_MAX_VALUE) limit = ISLET_FRAME_MAX_VALUE;
    if (size > limit - 1) size = limit - 1;
    uint8_t frame[ISLET_FRAME_MAX_VALUE];
    frame[0] = COMPANION_TLS_FRAME;
    memcpy(frame + 1, data, size);
    xSemaphoreTake(s_tls_confirm, 0);
    atomic_store(&s_tls_status, ESP_GATT_ERROR);
    if (esp_ble_gatts_send_indicate(s_gatts_if, s_conn_id, s_indicate_handle, size + 1, frame, true) != ESP_OK ||
        xSemaphoreTake(s_tls_confirm, pdMS_TO_TICKS(3000)) != pdTRUE ||
        generation != atomic_load(&s_generation) || atomic_load(&s_tls_status) != ESP_GATT_OK) return -1;
    return (int)size;
}

static void close_session(void)
{
    companion_secure_disconnect(atomic_load(&s_generation));
    s_secure = false;
    s_probe_pending = false;
    if (s_tls_confirm) xSemaphoreGive(s_tls_confirm);
    islet_device_rx_close(&s_rx);
    s_ack.active = false;
    s_ack.waiting_confirm = false;
    s_ack.next = 0;
    s_subscribed = false;
    s_encrypted_authenticated = false;
    s_congested = false;
}

static void try_start_advertising(void)
{
    if (!s_gatt_ready || !s_adv_data_ready || !s_scan_rsp_ready ||
        s_connected || s_advertising) {
        return;
    }
    uint32_t passkey = esp_random() % 1000000;
    if (esp_ble_gap_set_security_param(ESP_BLE_SM_SET_STATIC_PASSKEY, &passkey, sizeof(passkey)) != ESP_OK) return;
    s_passkey = passkey;
    const esp_err_t err = esp_ble_gap_start_advertising(&s_adv_params);
    if (err != ESP_OK) {
        fail_link("start advertising", err);
        return;
    }
    s_advertising = true;
}

static bool bonded(const uint8_t address[6])
{
    int count = esp_ble_get_bond_device_num();
    if (count <= 0) return false;
    esp_ble_bond_dev_t *peers = calloc(count, sizeof(*peers));
    if (!peers) return false;
    bool found = false;
    if (esp_ble_get_bond_device_list(&count, peers) == ESP_OK) {
        for (int i = 0; i < count; ++i) if (!memcmp(address, peers[i].bd_addr, 6)) { found = true; break; }
    }
    free(peers);
    return found;
}

bool islet_ble_pairing_active(void)
{
    const TickType_t started = atomic_load(&s_pairing_started);
    return started && xTaskGetTickCount() - started < pdMS_TO_TICKS(120000);
}

static void gap_event_handler(esp_gap_ble_cb_event_t event, esp_ble_gap_cb_param_t *param)
{
    switch (event) {
    case ESP_GAP_BLE_ADV_DATA_RAW_SET_COMPLETE_EVT:
        if (param->adv_data_raw_cmpl.status != ESP_BT_STATUS_SUCCESS) {
            fail_link("set advertising data", ESP_FAIL);
            break;
        }
        s_adv_data_ready = true;
        try_start_advertising();
        break;
    case ESP_GAP_BLE_SCAN_RSP_DATA_RAW_SET_COMPLETE_EVT:
        if (param->scan_rsp_data_raw_cmpl.status != ESP_BT_STATUS_SUCCESS) {
            fail_link("set scan response", ESP_FAIL);
            break;
        }
        s_scan_rsp_ready = true;
        try_start_advertising();
        break;
    case ESP_GAP_BLE_ADV_START_COMPLETE_EVT:
        if (param->adv_start_cmpl.status != ESP_BT_STATUS_SUCCESS) {
            s_advertising = false;
            fail_link("advertising start", ESP_FAIL);
            break;
        }
        s_advertising = true;
        ESP_LOGI(TAG, "BLE advertising started");
        if (s_connected) {
            show_link(ISLET_UI_LINK_CONNECTED, 0);
        } else {
            show_link(ISLET_UI_LINK_ADVERTISING, 0);
        }
        break;
    case ESP_GAP_BLE_ADV_STOP_COMPLETE_EVT:
        s_advertising = false;
        break;
    case ESP_GAP_BLE_SEC_REQ_EVT:
        if (!s_connected || memcmp(param->ble_security.ble_req.bd_addr, s_remote_bda, 6) != 0) {
            break;
        }
        if (esp_ble_gap_security_rsp(param->ble_security.ble_req.bd_addr,
                islet_ble_pairing_active() || bonded(param->ble_security.ble_req.bd_addr)) != ESP_OK) {
            ESP_LOGW(TAG, "Could not accept security request");
        }
        break;
    case ESP_GAP_BLE_PASSKEY_NOTIF_EVT:
        if (!s_connected || memcmp(param->ble_security.key_notif.bd_addr, s_remote_bda, 6) != 0) {
            break;
        }
        if (!islet_ble_pairing_active()) {
            esp_ble_gap_disconnect(param->ble_security.key_notif.bd_addr);
            break;
        }
        show_link(ISLET_UI_LINK_PAIRING, param->ble_security.key_notif.passkey);
        break;
    case ESP_GAP_BLE_AUTH_CMPL_EVT:
        if (!s_connected || memcmp(param->ble_security.auth_cmpl.bd_addr, s_remote_bda, 6) != 0) {
            break;
        }
        if (!param->ble_security.auth_cmpl.success) {
            s_encrypted_authenticated = false;
            show_link(ISLET_UI_LINK_CONNECTED, 0);
            ESP_LOGW(TAG, "Pairing failed, reason 0x%x",
                     (unsigned)param->ble_security.auth_cmpl.fail_reason);
            break;
        }
        atomic_store(&s_pairing_started, 0);
        s_encrypted_authenticated = true;
        show_link(s_subscribed ? ISLET_UI_LINK_READY : ISLET_UI_LINK_SECURED, 0);
        break;
    default:
        break;
    }
}

static size_t current_value_limit(void)
{
    size_t limit = s_mtu > 3 ? (size_t)s_mtu - 3 : 0;
    if (limit < ISLET_FRAME_MIN_VALUE) {
        limit = ISLET_FRAME_MIN_VALUE;
    }
    if (limit > ISLET_FRAME_MAX_VALUE) {
        limit = ISLET_FRAME_MAX_VALUE;
    }
    return limit;
}

static bool open_receiver(void)
{
    const size_t limit = current_value_limit();
    if (!islet_device_rx_open(&s_rx, limit, apply_snapshot, NULL)) {
        ESP_LOGE(TAG, "Could not open receiver with value limit %u", (unsigned)limit);
        return false;
    }
    ESP_LOGI(TAG, "Snapshot receiver opened, ATT MTU %u, value limit %u",
             (unsigned)s_mtu, (unsigned)limit);
    return true;
}

static void gatts_event_handler(esp_gatts_cb_event_t event, esp_gatt_if_t gatts_if,
                                esp_ble_gatts_cb_param_t *param)
{
    switch (event) {
    case ESP_GATTS_REG_EVT: {
        if (param->reg.status != ESP_GATT_OK) {
            fail_link("register GATT app", ESP_FAIL);
            break;
        }
        s_gatts_if = gatts_if;
        esp_gatt_srvc_id_t service = {
            .is_primary = true,
            .id = {.inst_id = 0, .uuid = {.len = ESP_UUID_LEN_128}},
        };
        memcpy(service.id.uuid.uuid.uuid128, k_service_uuid, sizeof(k_service_uuid));
        const esp_err_t err = esp_ble_gatts_create_service(
            gatts_if, &service, ISLET_BLE_ATTR_COUNT);
        if (err != ESP_OK) {
            fail_link("create GATT service", err);
        }
        break;
    }
    case ESP_GATTS_CREATE_EVT: {
        if (param->create.status != ESP_GATT_OK) {
            fail_link("GATT service created", ESP_FAIL);
            break;
        }
        s_service_handle = param->create.service_handle;
        if (esp_ble_gatts_start_service(s_service_handle) != ESP_OK) {
            fail_link("start GATT service", ESP_FAIL);
            break;
        }
        esp_bt_uuid_t uuid = {.len = ESP_UUID_LEN_128};
        memcpy(uuid.uuid.uuid128, k_write_uuid, sizeof(k_write_uuid));
        const esp_err_t err = esp_ble_gatts_add_char(
            s_service_handle, &uuid, ESP_GATT_PERM_WRITE_ENC_MITM,
            ESP_GATT_CHAR_PROP_BIT_WRITE, NULL, NULL);
        if (err != ESP_OK) {
            fail_link("add write characteristic", err);
        }
        break;
    }
    case ESP_GATTS_ADD_CHAR_EVT: {
        if (param->add_char.status != ESP_GATT_OK) {
            fail_link("add characteristic", ESP_FAIL);
            break;
        }
        if (s_write_handle == 0) {
            s_write_handle = param->add_char.attr_handle;
            esp_bt_uuid_t uuid = {.len = ESP_UUID_LEN_128};
            memcpy(uuid.uuid.uuid128, k_indicate_uuid, sizeof(k_indicate_uuid));
            const esp_err_t err = esp_ble_gatts_add_char(
                s_service_handle, &uuid, 0, ESP_GATT_CHAR_PROP_BIT_INDICATE, NULL, NULL);
            if (err != ESP_OK) {
                fail_link("add ACK characteristic", err);
            }
        } else if (s_indicate_handle == 0) {
            s_indicate_handle = param->add_char.attr_handle;
            esp_bt_uuid_t uuid = {
                .len = ESP_UUID_LEN_16,
                .uuid.uuid16 = ESP_GATT_UUID_CHAR_CLIENT_CONFIG,
            };
            const esp_err_t err = esp_ble_gatts_add_char_descr(
                s_service_handle, &uuid,
                ESP_GATT_PERM_READ_ENC_MITM | ESP_GATT_PERM_WRITE_ENC_MITM,
                NULL, NULL);
            if (err != ESP_OK) {
                fail_link("add ACK subscription descriptor", err);
            }
        } else {
            s_gatt_ready = true;
            ESP_LOGI(TAG, "GATT service ready (v1, v2 and v3)");
            try_start_advertising();
        }
        break;
    }
    case ESP_GATTS_ADD_CHAR_DESCR_EVT: {
        if (param->add_char_descr.status != ESP_GATT_OK) {
            fail_link("ACK subscription descriptor added", ESP_FAIL);
            break;
        }
        s_cccd_handle = param->add_char_descr.attr_handle;
        esp_bt_uuid_t uuid = {.len = ESP_UUID_LEN_128};
        memcpy(uuid.uuid.uuid128, k_capability_uuid, sizeof(k_capability_uuid));
        const esp_err_t err = esp_ble_gatts_add_char(s_service_handle, &uuid, ESP_GATT_PERM_READ_ENC_MITM,
            ESP_GATT_CHAR_PROP_BIT_READ, NULL, NULL);
        if (err != ESP_OK) fail_link("add companion capability", err);
        break;
    }
    case ESP_GATTS_CONNECT_EVT:
        if (s_connected) {
            ESP_LOGW(TAG, "Rejecting extra BLE connection");
            esp_ble_gap_disconnect(param->connect.remote_bda);
            break;
        }
        s_connected = true;
        s_advertising = false;
        s_conn_id = param->connect.conn_id;
        s_mtu = 23;
        memcpy(s_remote_bda, param->connect.remote_bda, sizeof(s_remote_bda));
        close_session();
        atomic_fetch_add(&s_generation, 1);
        s_ack.value_limit = 0;
        s_ack.length = 0;
        show_link(ISLET_UI_LINK_CONNECTED, 0);
        break;
    case ESP_GATTS_DISCONNECT_EVT:
        if (param->disconnect.conn_id != s_conn_id) {
            /* A second central may be rejected while the first link is active;
             * its later disconnect must not tear down the active session. */
            break;
        }
        ESP_LOGI(TAG, "BLE disconnected, reason 0x%02x", (unsigned)param->disconnect.reason);
        close_session();
        s_connected = false;
        s_conn_id = ISLET_BLE_INVALID_CONN;
        s_mtu = 23;
        s_ack.value_limit = 0;
        s_ack.length = 0;
        s_advertising = false;
        show_link(ISLET_UI_LINK_ADVERTISING, 0);
        try_start_advertising();
        break;
    case ESP_GATTS_MTU_EVT:
        if (param->mtu.conn_id == s_conn_id) {
            s_mtu = param->mtu.mtu;
            if (s_subscribed) {
                /* Preserve any in-progress reassembly. Every fragment is also
                 * bounded by its actual length inside the frame parser. */
                s_rx.value_limit = current_value_limit();
            }
            ESP_LOGI(TAG, "ATT MTU negotiated: %u", (unsigned)s_mtu);
        }
        break;
    case ESP_GATTS_READ_EVT: {
        if (!s_connected || param->read.conn_id != s_conn_id || !param->read.need_rsp) {
            break;
        }
        esp_gatt_rsp_t rsp;
        memset(&rsp, 0, sizeof(rsp));
        esp_gatt_status_t status = ESP_GATT_INVALID_HANDLE;
        if (param->read.handle == s_cccd_handle) {
            if (param->read.offset != 0) {
                status = ESP_GATT_INVALID_OFFSET;
            } else {
                rsp.attr_value.handle = param->read.handle;
                rsp.attr_value.len = 2;
                rsp.attr_value.value[0] = s_subscribed ? 0x02 : 0x00;
                rsp.attr_value.value[1] = 0x00;
                status = ESP_GATT_OK;
            }
        }
        esp_ble_gatts_send_response(gatts_if, param->read.conn_id, param->read.trans_id,
                                    status, status == ESP_GATT_OK ? &rsp : NULL);
        break;
    }
    case ESP_GATTS_WRITE_EVT: {
        if (!s_connected || param->write.conn_id != s_conn_id) {
            break;
        }
        if (param->write.is_prep) {
            if (param->write.need_rsp) {
                esp_ble_gatts_send_response(gatts_if, param->write.conn_id,
                                            param->write.trans_id, ESP_GATT_REQ_NOT_SUPPORTED, NULL);
            }
            break;
        }
        /* A delivered write is protected by the encrypted + MITM attribute
         * permissions above. Do not infer authentication from the connection. */
        if (param->write.handle == s_cccd_handle) {
            if (param->write.len != 2) {
                if (param->write.need_rsp) {
                    esp_ble_gatts_send_response(gatts_if, param->write.conn_id,
                                                param->write.trans_id, ESP_GATT_INVALID_ATTR_LEN, NULL);
                }
                break;
            }
            s_encrypted_authenticated = true;
            const uint16_t cccd = (uint16_t)param->write.value[0] |
                                  ((uint16_t)param->write.value[1] << 8);
            if ((cccd & 0x0002) != 0) {
                if (!s_subscribed) {
                    if (!open_receiver()) {
                        show_link(ISLET_UI_LINK_ERROR, 0);
                        break;
                    }
                    s_subscribed = true;
                }
                show_link(ISLET_UI_LINK_READY, 0);
            } else {
                islet_device_rx_close(&s_rx);
                s_subscribed = false;
                ack_cancel();
                show_link(ISLET_UI_LINK_SECURED, 0);
            }
            if (param->write.need_rsp) {
                esp_ble_gatts_send_response(gatts_if, param->write.conn_id,
                                            param->write.trans_id, ESP_GATT_OK, NULL);
            }
            ESP_LOGI(TAG, "ACK indications %s", s_subscribed ? "subscribed" : "disabled");
            break;
        }
        if (param->write.handle != s_write_handle) {
            if (param->write.need_rsp) {
                esp_ble_gatts_send_response(gatts_if, param->write.conn_id,
                                            param->write.trans_id, ESP_GATT_REQ_NOT_SUPPORTED, NULL);
            }
            break;
        }
        s_encrypted_authenticated = true;
        if (!s_subscribed) {
            ESP_LOGW(TAG, "Ignoring snapshot before ACK subscription");
            if (param->write.need_rsp) {
                esp_ble_gatts_send_response(gatts_if, param->write.conn_id,
                                            param->write.trans_id, ESP_GATT_INSUF_AUTHENTICATION, NULL);
            }
            break;
        }
        if (param->write.len == 1 && param->write.value[0] == 0xa3 && !s_secure) {
            uint8_t capability[] = {0xa3, 2};
            if (param->write.need_rsp) esp_ble_gatts_send_response(gatts_if, param->write.conn_id,
                param->write.trans_id, ESP_GATT_OK, NULL);
            if (!s_probe_pending) s_probe_pending = esp_ble_gatts_send_indicate(gatts_if,
                s_conn_id, s_indicate_handle, sizeof(capability), capability, true) == ESP_OK;
            break;
        }
        if (param->write.len > 1 && param->write.value[0] == COMPANION_TLS_FRAME) {
            bool ok = !s_ack.waiting_confirm && s_tls_confirm != NULL;
            if (ok) {
                s_secure = true;
                ok = companion_secure_receive(atomic_load(&s_generation), param->write.value + 1, param->write.len - 1u);
            }
            if (param->write.need_rsp) esp_ble_gatts_send_response(gatts_if, param->write.conn_id,
                param->write.trans_id, ok ? ESP_GATT_OK : ESP_GATT_INSUF_RESOURCE, NULL);
            break;
        }
        if (s_secure) {
            if (param->write.need_rsp) esp_ble_gatts_send_response(gatts_if, param->write.conn_id,
                param->write.trans_id, ESP_GATT_REQ_NOT_SUPPORTED, NULL);
            break;
        }
        islet_device_ack_t ack;
        const islet_device_rx_result_t result = islet_device_rx_push(
            &s_rx, param->write.value, param->write.len, &ack);
        if (result == ISLET_DEVICE_RX_ACK) {
            start_ack(&ack);
        } else if (result == ISLET_DEVICE_RX_REJECTED) {
            ESP_LOGW(TAG, "Rejected snapshot fragment/value (%u bytes)", (unsigned)param->write.len);
        }
        if (param->write.need_rsp) {
            esp_ble_gatts_send_response(gatts_if, param->write.conn_id,
                                        param->write.trans_id, ESP_GATT_OK, NULL);
        }
        break;
    }
    case ESP_GATTS_CONF_EVT:
        if (s_probe_pending && param->conf.conn_id == s_conn_id && param->conf.handle == s_indicate_handle) {
            s_probe_pending = false;
            break;
        }
        if (s_secure && param->conf.conn_id == s_conn_id && param->conf.handle == s_indicate_handle) {
            atomic_store(&s_tls_status, param->conf.status);
            xSemaphoreGive(s_tls_confirm);
            break;
        }
        if (param->conf.conn_id != s_conn_id || param->conf.handle != s_indicate_handle ||
            !s_ack.waiting_confirm || !s_ack.active) {
            break;
        }
        s_ack.waiting_confirm = false;
        if (param->conf.status != ESP_GATT_OK) {
            ESP_LOGW(TAG, "ACK indication not confirmed, status %d", (int)param->conf.status);
            ack_cancel();
            break;
        }
        if (s_ack.next >= s_ack.count) {
            s_ack.active = false;
        } else {
            send_ack_next();
        }
        break;
    case ESP_GATTS_CONGEST_EVT:
        if (param->congest.conn_id != s_conn_id) {
            break;
        }
        s_congested = param->congest.congested;
        if (!s_congested) {
            send_ack_next();
        }
        break;
    case ESP_GATTS_EXEC_WRITE_EVT:
        esp_ble_gatts_send_response(gatts_if, param->exec_write.conn_id,
                                    param->exec_write.trans_id, ESP_GATT_REQ_NOT_SUPPORTED, NULL);
        break;
    default:
        break;
    }
}

static esp_err_t start_bluedroid(void)
{
    esp_err_t err = esp_hosted_init();
    if (err != ESP_OK) {
        return err;
    }
    err = esp_hosted_slave_reset();
    if (err != ESP_OK) {
        return err;
    }

    const esp_bluedroid_hci_driver_operations_t operations = {
        .send = hosted_hci_bluedroid_send,
        .check_send_available = hosted_hci_bluedroid_check_send_available,
        .register_host_callback = hosted_hci_bluedroid_register_host_callback,
    };
    err = esp_bluedroid_attach_hci_driver(&operations);
    if (err != ESP_OK) {
        return err;
    }
    err = esp_bluedroid_init();
    if (err != ESP_OK) {
        return err;
    }
    err = esp_bluedroid_enable();
    if (err != ESP_OK) {
        return err;
    }
    return ESP_OK;
}

static esp_err_t configure_bt(void)
{
    esp_err_t err = esp_ble_gap_set_device_name("Islet Pet");
    if (err != ESP_OK) {
        return err;
    }
    err = esp_ble_gatts_register_callback(gatts_event_handler);
    if (err != ESP_OK) {
        return err;
    }
    err = esp_ble_gap_register_callback(gap_event_handler);
    if (err != ESP_OK) {
        return err;
    }

    const uint8_t auth_req = ESP_LE_AUTH_REQ_SC_MITM_BOND;
    const uint8_t iocap = ESP_IO_CAP_OUT;
    const uint8_t key_size = 16;
    const uint8_t init_key = ESP_BLE_ENC_KEY_MASK | ESP_BLE_ID_KEY_MASK;
    const uint8_t rsp_key = ESP_BLE_ENC_KEY_MASK | ESP_BLE_ID_KEY_MASK;
    const uint8_t auth_option = ESP_BLE_ONLY_ACCEPT_SPECIFIED_AUTH_ENABLE;
    const uint8_t oob_support = ESP_BLE_OOB_DISABLE;
    if (esp_ble_gap_set_security_param(ESP_BLE_SM_AUTHEN_REQ_MODE,
                                       (void *)&auth_req, sizeof(auth_req)) != ESP_OK ||
        esp_ble_gap_set_security_param(ESP_BLE_SM_IOCAP_MODE,
                                       (void *)&iocap, sizeof(iocap)) != ESP_OK ||
        esp_ble_gap_set_security_param(ESP_BLE_SM_MAX_KEY_SIZE,
                                       (void *)&key_size, sizeof(key_size)) != ESP_OK ||
        esp_ble_gap_set_security_param(ESP_BLE_SM_SET_INIT_KEY,
                                       (void *)&init_key, sizeof(init_key)) != ESP_OK ||
        esp_ble_gap_set_security_param(ESP_BLE_SM_SET_RSP_KEY,
                                       (void *)&rsp_key, sizeof(rsp_key)) != ESP_OK ||
        esp_ble_gap_set_security_param(ESP_BLE_SM_ONLY_ACCEPT_SPECIFIED_SEC_AUTH,
                                       (void *)&auth_option, sizeof(auth_option)) != ESP_OK ||
        esp_ble_gap_set_security_param(ESP_BLE_SM_OOB_SUPPORT,
                                       (void *)&oob_support, sizeof(oob_support)) != ESP_OK) {
        return ESP_FAIL;
    }
    err = esp_ble_gatt_set_local_mtu(ISLET_BLE_LOCAL_MTU);
    if (err != ESP_OK) {
        return err;
    }
    err = esp_ble_gatts_app_register(ISLET_BLE_APP_ID);
    if (err != ESP_OK) {
        return err;
    }
    err = esp_ble_gap_config_adv_data_raw(s_adv_data, sizeof(s_adv_data));
    if (err != ESP_OK) {
        return err;
    }
    err = esp_ble_gap_config_scan_rsp_data_raw(s_scan_rsp_data, sizeof(s_scan_rsp_data));
    if (err != ESP_OK) {
        return err;
    }
    return ESP_OK;
}

static void radio_task(void *context)
{
    (void)context;
    show_link(ISLET_UI_LINK_STARTING, 0);
    esp_err_t err = start_bluedroid();
    if (err == ESP_OK) {
        err = configure_bt();
    }
    if (err != ESP_OK) {
        fail_link("BLE startup", err);
    } else {
        ESP_LOGI(TAG, "BLE host initialized; configuring GATT advertising");
    }
    vTaskDelete(NULL);
}

esp_err_t islet_ble_server_start(void)
{
    s_tls_confirm = xSemaphoreCreateBinary();
    if (!s_tls_confirm) return ESP_ERR_NO_MEM;
    companion_secure_start(write_tls);
    const BaseType_t created = xTaskCreate(radio_task, "islet_ble", 8192, NULL, 5, NULL);
    if (created != pdPASS) {
        show_link(ISLET_UI_LINK_ERROR, 0);
        return ESP_ERR_NO_MEM;
    }
    return ESP_OK;
}


bool islet_ble_enabled(void)
{
    nvs_handle_t handle;
    uint8_t active = 1;
    if (nvs_open("islet_config", NVS_READONLY, &handle) == ESP_OK) {
        nvs_get_u8(handle, "bluetooth", &active);
        nvs_close(handle);
    }
    return active != 0;
}

bool islet_ble_save_enabled(bool enabled)
{
    nvs_handle_t handle;
    if (nvs_open("islet_config", NVS_READWRITE, &handle) != ESP_OK) return false;
    esp_err_t result = nvs_set_u8(handle, "bluetooth", enabled);
    if (result == ESP_OK) result = nvs_commit(handle);
    nvs_close(handle);
    return result == ESP_OK;
}

void islet_ble_disconnect(bool pause)
{
    if (pause && companion_secure_send(24, NULL, 0)) return;
    if (s_connected) esp_ble_gap_disconnect(s_remote_bda);
}

void islet_ble_pairing(bool allow)
{
    atomic_store(&s_pairing_started, allow ? xTaskGetTickCount() : 0);
    if (s_connected) islet_ble_disconnect(false);
    else if (allow) {
        uint32_t code = esp_random() % 1000000;
        if (code == s_passkey) code = (code + 1) % 1000000;
        if (esp_ble_gap_set_security_param(ESP_BLE_SM_SET_STATIC_PASSKEY, &code, sizeof(code)) == ESP_OK)
            s_passkey = code;
    }
}
