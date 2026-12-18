#ifndef ISLET_DEVICE_FRAMES_H
#define ISLET_DEVICE_FRAMES_H

#include <stddef.h>
#include <stdint.h>

enum {
    ISLET_FRAME_HEADER = 7,
    ISLET_FRAME_MIN_VALUE = 20,
    ISLET_FRAME_MAX_VALUE = 512,
    ISLET_FRAME_MAX_MESSAGE = 2048,
};

typedef enum {
    ISLET_FRAME_INVALID = -2,
    ISLET_FRAME_OUT_OF_ORDER = -1,
    ISLET_FRAME_MORE = 0,
    ISLET_FRAME_COMPLETE = 1,
} islet_frame_result_t;

/* Caller-owned bounded state, zero initialized; one instance per direction.
 * Reset on disconnect. The completed message remains in payload[0..length)
 * until the next call. No semantic validation or authentication is performed.
 */
typedef struct {
    uint8_t payload[ISLET_FRAME_MAX_MESSAGE];
    size_t length;
    size_t chunk_length;
    uint32_t transfer_id;
    uint8_t count;
    uint8_t next;
} islet_frame_rx_t;

/* Returns zero for an invalid length or negotiated value limit. */
uint8_t islet_frame_count(size_t length, size_t value_limit);

/* Returns bytes written, or zero on error. Input/output buffers must not overlap. */
size_t islet_frame_encode(const uint8_t *payload, size_t length, uint32_t transfer_id,
                          size_t value_limit, uint8_t index, uint8_t *out, size_t capacity);

/* value must not alias rx. An invalid or out-of-order fragment cancels assembly. */
islet_frame_result_t islet_frame_push(islet_frame_rx_t *rx, const uint8_t *value, size_t length);

#endif
