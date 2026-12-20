#ifndef COMPANION_OTA_H
#define COMPANION_OTA_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/* Pure BLE OTA protocol model (message types 40-46). This header must not
 * include ESP-IDF or LVGL so host tests can compile the module standalone. */

#define ISLET_OTA_BLOCK_SIZE 2048u
#define ISLET_OTA_CHECKPOINT_BYTES 4096u
#define ISLET_OTA_HEADER_BYTES 106u
#define ISLET_OTA_BOARD_BYTES 16u
#define ISLET_OTA_LAYOUT_BYTES 16u
#define ISLET_OTA_VERSION_BYTES 32u
#define ISLET_OTA_QUERY 40u
#define ISLET_OTA_RESULT 46u
#define ISLET_OTA_REPLY_BYTES 7u

typedef enum {
    ISLET_OTA_IDLE = 0,
    ISLET_OTA_RECEIVING = 1,
    ISLET_OTA_READY = 2,
    ISLET_OTA_PAUSED = 3,
    ISLET_OTA_ACTIVATING = 4,
    ISLET_OTA_DONE = 5,
    ISLET_OTA_FAILED = 6,
    ISLET_OTA_CANCELLED = 7
} islet_ota_state_t;

/* Wire layout of message 41: 106 bytes, multi-byte fields little-endian. */
typedef struct {
    uint8_t schema;
    uint8_t reserved;
    uint32_t version_code;
    uint32_t package_size;
    uint8_t board_model[ISLET_OTA_BOARD_BYTES];
    uint8_t layout[ISLET_OTA_LAYOUT_BYTES];
    uint8_t version[ISLET_OTA_VERSION_BYTES];
    uint8_t package_digest[32];
} islet_ota_header_t;

typedef struct {
    void *ctx;
    /* Accepts the start header: fake targets are acceptable only for tests. */
    bool (*accept_header)(void *, const islet_ota_header_t *);
    bool (*sha256)(void *, const uint8_t *, size_t, uint8_t out[32]);
    bool (*write_block)(void *, uint16_t block_index, const uint8_t *, size_t);
    bool (*save_checkpoint)(void *, const uint8_t digest[32], uint32_t confirmed_bytes);
    bool (*load_checkpoint)(void *, uint8_t digest[32], uint32_t *);
    bool (*clear_checkpoint)(void *);
    bool (*verify_prefix)(void *, uint32_t confirmed_bytes);
    bool (*verify_package)(void *, uint32_t size, const uint8_t digest[32]);
    bool (*activate)(void *);
    uint32_t (*activation_blockers)(void *);
} islet_ota_ops_t;

typedef struct {
    islet_ota_state_t state;
    const islet_ota_ops_t *ops;
    islet_ota_header_t header;
    bool has_header;
    uint32_t confirmed;
    uint16_t next_block;
    uint32_t since_checkpoint;
} islet_ota_t;

typedef struct {
    uint8_t result;
    uint32_t confirmed;
    uint8_t state;
} islet_ota_poll_result_t;

void islet_ota_init(islet_ota_t *ota, const islet_ota_ops_t *ops);
size_t islet_ota_receive(islet_ota_t *ota, uint8_t type, const uint8_t *data,
                         size_t size, uint8_t *reply, size_t capacity);
void islet_ota_disconnect(islet_ota_t *ota);
islet_ota_poll_result_t islet_ota_poll(islet_ota_t *ota, uint32_t *blockers);

#endif
