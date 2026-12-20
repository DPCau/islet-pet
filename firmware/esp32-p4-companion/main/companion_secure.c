#include "companion_secure.h"

#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>
#include <stdio.h>
#include "board.h"
#include "esp_random.h"
#include "esp_log.h"
#include "esp_heap_caps.h"
#include "freertos/FreeRTOS.h"
#include "freertos/queue.h"
#include "freertos/task.h"
#include "mbedtls/pk.h"
#include "mbedtls/ssl.h"
#include "mbedtls/x509_crt.h"
#include "nvs.h"
#include "psa/crypto.h"
#include "touch_self_test.h"
#include "companion_content.h"
#include "companion_ota.h"

#define V4_ALPN "islet-companion/4"
#define V3_ALPN "islet-companion/3"
#define TRUST 1
#define READY 2
#define REVOKE 4
#define HEARTBEAT 25
#define PAUSE 24
#define TRUST_NAMESPACE "islet_trust"

static const char *TAG = "companion_tls";
static const char *CODE_LABEL = "EXPORTER-Islet-device-confirmation";
static QueueHandle_t s_input, s_output;
static companion_write_fn s_write;
static atomic_uint s_generation, s_approved, s_ready;
static atomic_bool s_forget;

typedef struct { uint32_t generation; uint16_t length; uint8_t data[511]; } fragment_t;
typedef struct { uint32_t generation; uint16_t length; uint8_t type; uint8_t *data; } message_t;
typedef struct {
    uint32_t generation;
    fragment_t fragment;
    size_t offset;
    TickType_t handshake_started;
    uint8_t pin[32];
    bool has_pin;
} session_t;

static bool get_blob(const char *key, void *data, size_t *len)
{
    nvs_handle_t h;
    if (nvs_open(TRUST_NAMESPACE, NVS_READONLY, &h) != ESP_OK) return false;
    const esp_err_t err = nvs_get_blob(h, key, data, len);
    nvs_close(h);
    return err == ESP_OK;
}

static bool set_blob(const char *key, const void *data, size_t len)
{
    nvs_handle_t h;
    if (nvs_open(TRUST_NAMESPACE, NVS_READWRITE, &h) != ESP_OK) return false;
    esp_err_t err = data ? nvs_set_blob(h, key, data, len) : nvs_erase_key(h, key);
    if (err == ESP_OK) err = nvs_commit(h);
    nvs_close(h);
    return err == ESP_OK || (!data && err == ESP_ERR_NVS_NOT_FOUND);
}

static int random_bytes(void *ctx, unsigned char *output, size_t len)
{
    (void)ctx;
    esp_fill_random(output, len);
    return 0;
}

/* Both halves of the identity are written in one NVS blob. */
typedef struct { uint16_t key_len, cert_len; uint8_t key[192], cert[640]; } identity_t;

static int make_identity(identity_t *id)
{
    int result;
    uint8_t key[sizeof(id->key)], certificate[sizeof(id->cert)];
    mbedtls_pk_context pk;
    mbedtls_x509write_cert writer;
    uint8_t serial[16];
    random_bytes(NULL, serial, sizeof(serial));
    serial[0] = (serial[0] & 0x7f) | 1;
    mbedtls_pk_init(&pk);
    mbedtls_x509write_crt_init(&writer);
    mbedtls_x509write_crt_set_version(&writer, MBEDTLS_X509_CRT_VERSION_3);
    mbedtls_x509write_crt_set_md_alg(&writer, MBEDTLS_MD_SHA256);
    if ((result = mbedtls_pk_setup(&pk, mbedtls_pk_info_from_type(MBEDTLS_PK_ECKEY))) != 0 ||
        (result = mbedtls_ecp_gen_key(MBEDTLS_ECP_DP_SECP256R1, mbedtls_pk_ec(pk), random_bytes, NULL)) != 0 ||
        (result = mbedtls_x509write_crt_set_serial_raw(&writer, serial, sizeof(serial))) != 0 ||
        (result = mbedtls_x509write_crt_set_subject_name(&writer, "CN=islet-board")) != 0 ||
        (result = mbedtls_x509write_crt_set_issuer_name(&writer, "CN=islet-board")) != 0 ||
        (result = mbedtls_x509write_crt_set_validity(&writer, "20200101000000", "20991231235959")) != 0 ||
        (result = mbedtls_x509write_crt_set_key_usage(&writer, MBEDTLS_X509_KU_DIGITAL_SIGNATURE)) != 0)
        goto done;
    mbedtls_x509write_crt_set_subject_key(&writer, &pk);
    mbedtls_x509write_crt_set_issuer_key(&writer, &pk);
    result = mbedtls_pk_write_key_der(&pk, key, sizeof(key));
    if (result <= 0) goto done;
    id->key_len = (uint16_t)result;
    memcpy(id->key, key + sizeof(key) - id->key_len, id->key_len);
    result = mbedtls_x509write_crt_der(&writer, certificate, sizeof(certificate), random_bytes, NULL);
    if (result <= 0) goto done;
    id->cert_len = (uint16_t)result;
    memcpy(id->cert, certificate + sizeof(certificate) - id->cert_len, id->cert_len);
    result = set_blob("identity", id, sizeof(*id)) ? 0 : -1;
done:
    mbedtls_x509write_crt_free(&writer);
    mbedtls_pk_free(&pk);
    mbedtls_platform_zeroize(key, sizeof(key));
    return result;
}

static bool digest(const mbedtls_x509_crt *cert, uint8_t result[32])
{
    size_t size = 0;
    return cert && psa_hash_compute(PSA_ALG_SHA_256, cert->raw.p, cert->raw.len,
                                    result, 32, &size) == PSA_SUCCESS && size == 32;
}

static int verify(void *ctx, mbedtls_x509_crt *crt, int depth, uint32_t *flags)
{
    const session_t *session = ctx;
    uint8_t pin[32];
    if (depth != 0 || !digest(crt, pin) || (session->has_pin && memcmp(pin, session->pin, 32)))
        return MBEDTLS_ERR_X509_CERT_VERIFY_FAILED;
    /* This is a self-signed device identity. CertificateVerify still proves
     * possession. The user compares the exporter before any application data. */
    *flags = 0;
    return 0;
}

static int read_ble(void *ctx, unsigned char *buffer, size_t capacity)
{
    session_t *session = ctx;
    if (session->generation != atomic_load(&s_generation)) return MBEDTLS_ERR_SSL_CONN_EOF;
    if (session->handshake_started && xTaskGetTickCount() - session->handshake_started > pdMS_TO_TICKS(15000))
        return MBEDTLS_ERR_SSL_TIMEOUT;
    if (session->offset == session->fragment.length) {
        if (!xQueueReceive(s_input, &session->fragment, pdMS_TO_TICKS(40))) return MBEDTLS_ERR_SSL_WANT_READ;
        if (session->fragment.generation != session->generation) return MBEDTLS_ERR_SSL_CONN_EOF;
        session->offset = 0;
    }
    size_t count = session->fragment.length - session->offset;
    if (count > capacity) count = capacity;
    memcpy(buffer, session->fragment.data + session->offset, count);
    session->offset += count;
    return (int)count;
}

static int write_ble(void *ctx, const unsigned char *data, size_t length)
{
    const session_t *session = ctx;
    if (session->generation != atomic_load(&s_generation)) return MBEDTLS_ERR_SSL_CONN_EOF;
    const int written = s_write(session->generation, data, length);
    return written > 0 ? written : MBEDTLS_ERR_SSL_CONN_EOF;
}

static bool send_tls(mbedtls_ssl_context *ssl, uint8_t type, const uint8_t *data, size_t len)
{
    if (len > COMPANION_MAX_PAYLOAD) return false;
    const uint8_t header[] = {type, (uint8_t)len, (uint8_t)(len >> 8)};
    if (mbedtls_ssl_write(ssl, header, sizeof(header)) != sizeof(header)) return false;
    for (size_t off = 0; off < len;) {
        const int n = mbedtls_ssl_write(ssl, data + off, len - off);
        if (n <= 0) return false;
        off += (size_t)n;
    }
    return true;
}

static void update_ui(islet_ui_link_t state, uint32_t code)
{
    if (board_display_lock()) {
        islet_ui_set_link(state, code);
        board_display_unlock();
    }
}

static bool serve(mbedtls_ssl_context *ssl, session_t *session, islet_ota_t *ota)
{
    uint8_t peer_pin[32], exporter[4];
    if (!digest(mbedtls_ssl_get_peer_cert(ssl), peer_pin) ||
        mbedtls_ssl_export_keying_material(ssl, exporter, sizeof(exporter),
            CODE_LABEL, strlen(CODE_LABEL), NULL, 0, 0) != 0) return false;
    const uint32_t code = ((uint32_t)exporter[0] << 24 | (uint32_t)exporter[1] << 16 |
                           (uint32_t)exporter[2] << 8 | exporter[3]) % 1000000;
    if (!session->has_pin) update_ui(ISLET_UI_LINK_CONFIRM_DEVICE, code);
    const char *protocol = mbedtls_ssl_get_alpn_protocol(ssl);
    const bool v4 = protocol && strcmp(protocol, V4_ALPN) == 0;
    const bool enhanced = v4 || (protocol && strcmp(protocol, V3_ALPN) == 0);
    const TickType_t start = xTaskGetTickCount();
    TickType_t last_rx = start;
    bool remote = false, ready = false;
    uint8_t *buffer = heap_caps_malloc(COMPANION_MAX_PAYLOAD + 3, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT);
    if (!buffer) return false;
    size_t have = 0;
    while (session->generation == atomic_load(&s_generation)) {
        if (atomic_exchange(&s_forget, false)) {
            set_blob("peer", NULL, 0);
            islet_ota_init(ota, NULL);
            if (ready) send_tls(ssl, REVOKE, NULL, 0);
            break;
        }
        if (!ready && remote && (session->has_pin || atomic_load(&s_approved) == session->generation)) {
            if (!session->has_pin && !set_blob("peer", peer_pin, sizeof(peer_pin))) break;
            ready = send_tls(ssl, READY, NULL, 0);
            if (!ready) break;
            atomic_store(&s_ready, session->generation);
            update_ui(ISLET_UI_LINK_TRUSTED, 0);
        }
        if (!ready && xTaskGetTickCount() - start > pdMS_TO_TICKS(180000)) break;
        if (ready && xTaskGetTickCount() - last_rx > pdMS_TO_TICKS(15000)) break;
        message_t output;
        if (ready && xQueueReceive(s_output, &output, 0)) {
            const bool ok = output.generation != session->generation || send_tls(ssl, output.type, output.data, output.length);
            free(output.data);
            if (!ok || (output.generation == session->generation && output.type == PAUSE)) break;
        }
        const int count = mbedtls_ssl_read(ssl, buffer + have, COMPANION_MAX_PAYLOAD + 3 - have);
        if (count == MBEDTLS_ERR_SSL_WANT_READ || count == MBEDTLS_ERR_SSL_WANT_WRITE) continue;
        if (count <= 0) break;
        last_rx = xTaskGetTickCount();
        have += (size_t)count;
        while (have >= 3) {
            const size_t len = buffer[1] | ((size_t)buffer[2] << 8);
            if (len > COMPANION_MAX_PAYLOAD) goto done;
            if (have < len + 3) break;
            if (buffer[0] == TRUST && len == 0 && !remote) remote = true;
            else if (buffer[0] == REVOKE && len == 0 && ready) {
                set_blob("peer", NULL, 0);
                islet_ota_init(ota, NULL);
                goto done;
            } else if (ready && buffer[0] == HEARTBEAT && len == 0) {
                if (!send_tls(ssl, HEARTBEAT, NULL, 0)) goto done;
            } else if (buffer[0] >= ISLET_OTA_QUERY && buffer[0] <= ISLET_OTA_RESULT) {
                if (!ready || !v4 || buffer[0] == ISLET_OTA_RESULT) goto done;
                uint8_t reply[ISLET_OTA_REPLY_BYTES];
                const size_t reply_len = islet_ota_receive(ota, buffer[0], buffer + 3, len,
                                                           reply, sizeof(reply));
                if (!reply_len || !send_tls(ssl, ISLET_OTA_RESULT, reply, reply_len)) goto done;
            } else if (buffer[0] == 3 && len != (enhanced ? 19u : 17u)) goto done;
            else if (buffer[0] == 27 && !enhanced) goto done;
            else if (!ready || !companion_content_receive(buffer[0], buffer + 3, len)) goto done;
            have -= len + 3;
            memmove(buffer, buffer + len + 3, have);
        }
    }
done:
    free(buffer);
    return false;
}

static int run_tls(session_t *session, islet_ota_t *ota)
{
    int result = -1;
    identity_t id = {0};
    size_t id_len = sizeof(id), pin_len = sizeof(session->pin);
    session->has_pin = get_blob("peer", session->pin, &pin_len) && pin_len == sizeof(session->pin);
    if (!get_blob("identity", &id, &id_len) && make_identity(&id) != 0) return result;
    if (id_len != sizeof(id) || id.cert_len > sizeof(id.cert) || id.key_len > sizeof(id.key)) return result;
    mbedtls_ssl_config config;
    mbedtls_ssl_context ssl;
    mbedtls_pk_context key;
    mbedtls_x509_crt cert;
    mbedtls_ssl_config_init(&config);
    mbedtls_ssl_init(&ssl);
    mbedtls_pk_init(&key);
    mbedtls_x509_crt_init(&cert);
    if ((result = mbedtls_pk_parse_key(&key, id.key, id.key_len, NULL, 0, random_bytes, NULL)) != 0 ||
        (result = mbedtls_x509_crt_parse_der(&cert, id.cert, id.cert_len)) != 0 ||
        (result = mbedtls_ssl_config_defaults(&config, MBEDTLS_SSL_IS_SERVER, MBEDTLS_SSL_TRANSPORT_STREAM, MBEDTLS_SSL_PRESET_DEFAULT)) != 0)
        goto done;
    static const char *protocols[] = {V4_ALPN, V3_ALPN, NULL};
    if ((result = mbedtls_ssl_conf_alpn_protocols(&config, protocols)) != 0) goto done;
    mbedtls_ssl_conf_min_tls_version(&config, MBEDTLS_SSL_VERSION_TLS1_3);
    mbedtls_ssl_conf_max_tls_version(&config, MBEDTLS_SSL_VERSION_TLS1_3);
    mbedtls_ssl_conf_authmode(&config, MBEDTLS_SSL_VERIFY_REQUIRED);
    mbedtls_ssl_conf_ca_chain(&config, &cert, NULL);
#if defined(MBEDTLS_SSL_SRV_C) && defined(MBEDTLS_SSL_PROTO_TLS1_2)
    mbedtls_ssl_conf_cert_req_ca_list(&config, MBEDTLS_SSL_CERT_REQ_CA_LIST_DISABLED);
#endif
    mbedtls_ssl_conf_verify(&config, verify, session);
    mbedtls_ssl_conf_rng(&config, random_bytes, NULL);
    if ((result = mbedtls_ssl_conf_own_cert(&config, &cert, &key)) != 0 ||
        (result = mbedtls_ssl_setup(&ssl, &config)) != 0) goto done;
    mbedtls_ssl_set_bio(&ssl, session, write_ble, read_ble, NULL);
    session->handshake_started = xTaskGetTickCount();
    do { result = mbedtls_ssl_handshake(&ssl); }
    while (result == MBEDTLS_ERR_SSL_WANT_READ || result == MBEDTLS_ERR_SSL_WANT_WRITE);
    if (result == 0) {
        session->handshake_started = 0;
        ESP_LOGI(TAG, "TLS handshake completed");
        serve(&ssl, session, ota);
    }
done:
    mbedtls_platform_zeroize(&id, sizeof(id));
    mbedtls_ssl_free(&ssl);
    mbedtls_ssl_config_free(&config);
    mbedtls_x509_crt_free(&cert);
    mbedtls_pk_free(&key);
    return result;
}

static void secure_task(void *ctx)
{
    (void)ctx;
    if (psa_crypto_init() != PSA_SUCCESS) { vTaskDelete(NULL); return; }
    uint32_t blocked = 0;
    islet_ota_t ota;
    islet_ota_init(&ota, NULL);
    for (;;) {
        session_t session = {0};
        if (atomic_exchange(&s_forget, false)) {
            set_blob("peer", NULL, 0);
            islet_ota_init(&ota, NULL);
        }
        if (!xQueueReceive(s_input, &session.fragment, pdMS_TO_TICKS(100))) continue;
        session.generation = session.fragment.generation;
        if (!session.generation || session.generation == blocked || session.generation != atomic_load(&s_generation)) continue;
        const int status = run_tls(&session, &ota);
        islet_ota_disconnect(&ota);
        if (status != 0) ESP_LOGW(TAG, "Handshake ended (%d)", status);
        atomic_store(&s_ready, 0);
        message_t abandoned;
        while (xQueueReceive(s_output, &abandoned, 0) == pdPASS) free(abandoned.data);
        blocked = session.generation;
        companion_content_disconnect();
        if (session.generation == atomic_load(&s_generation)) {
            update_ui(ISLET_UI_LINK_SECURE_FAILED, 0);
        }
    }
}

void companion_secure_start(companion_write_fn write)
{
    s_write = write;
    s_input = xQueueCreate(12, sizeof(fragment_t));
    s_output = xQueueCreate(8, sizeof(message_t));
    if (s_input && s_output && xTaskCreate(secure_task, "islet_secure", 16384, NULL, 4, NULL) == pdPASS) return;
    if (s_input) vQueueDelete(s_input);
    if (s_output) vQueueDelete(s_output);
    s_input = s_output = NULL;
}

bool companion_secure_receive(uint32_t generation, const uint8_t *data, size_t size)
{
    fragment_t fragment = {.generation = generation, .length = (uint16_t)size};
    if (!s_input || !size || size > sizeof(fragment.data)) return false;
    atomic_store(&s_generation, generation);
    memcpy(fragment.data, data, size);
    return xQueueSend(s_input, &fragment, 0) == pdPASS;
}

void companion_secure_disconnect(uint32_t generation)
{
    if (generation == atomic_load(&s_generation)) {
        atomic_store(&s_generation, 0);
        atomic_store(&s_ready, 0);
    }
}

void companion_secure_approve(void) { atomic_store(&s_approved, atomic_load(&s_generation)); }
void companion_secure_forget(void) { atomic_store(&s_forget, true); }

bool companion_secure_send(uint8_t type, const uint8_t *bytes, size_t length)
{
    message_t msg = {.generation = atomic_load(&s_ready), .type = type, .length = (uint16_t)length};
    if (!msg.generation || msg.generation != atomic_load(&s_generation) || !s_output || length > COMPANION_MAX_PAYLOAD) return false;
    if (length) {
        msg.data = malloc(length);
        if (!msg.data) return false;
        memcpy(msg.data, bytes, length);
    }
    if (xQueueSend(s_output, &msg, 0) == pdPASS) return true;
    free(msg.data);
    return false;
}
