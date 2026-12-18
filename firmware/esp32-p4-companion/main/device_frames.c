#include "device_frames.h"

#include <stdbool.h>
#include <string.h>

enum {
    FRAME_VERSION = 0xa1,
    MIN_CHUNK = ISLET_FRAME_MIN_VALUE - ISLET_FRAME_HEADER,
    MAX_PARTS = (ISLET_FRAME_MAX_MESSAGE + MIN_CHUNK - 1) / MIN_CHUNK,
};

uint8_t islet_frame_count(size_t length, size_t value_limit)
{
    if (!length || length > ISLET_FRAME_MAX_MESSAGE || value_limit < ISLET_FRAME_MIN_VALUE ||
        value_limit > ISLET_FRAME_MAX_VALUE) {
        return 0;
    }
    const size_t chunk = value_limit - ISLET_FRAME_HEADER;
    return (uint8_t)((length + chunk - 1) / chunk);
}

size_t islet_frame_encode(const uint8_t *payload, size_t length, uint32_t transfer_id,
                          size_t value_limit, uint8_t index, uint8_t *out, size_t capacity)
{
    const uint8_t count = islet_frame_count(length, value_limit);
    if (!payload || !out || !transfer_id || index >= count) {
        return 0;
    }
    size_t chunk = value_limit - ISLET_FRAME_HEADER;
    const size_t offset = index * chunk;
    if (chunk > length - offset) {
        chunk = length - offset;
    }
    if (capacity < ISLET_FRAME_HEADER + chunk) {
        return 0;
    }
    out[0] = FRAME_VERSION;
    for (unsigned i = 0; i < 4; ++i) {
        out[1 + i] = (uint8_t)(transfer_id >> (8 * i));
    }
    out[5] = index;
    out[6] = count;
    memcpy(out + ISLET_FRAME_HEADER, payload + offset, chunk);
    return ISLET_FRAME_HEADER + chunk;
}

static islet_frame_result_t discard(islet_frame_rx_t *rx, islet_frame_result_t error)
{
    rx->length = 0;
    rx->count = 0;
    return error;
}

islet_frame_result_t islet_frame_push(islet_frame_rx_t *rx, const uint8_t *value, size_t length)
{
    if (!value || length <= ISLET_FRAME_HEADER || length > ISLET_FRAME_MAX_VALUE ||
        value[0] != FRAME_VERSION) {
        return discard(rx, ISLET_FRAME_INVALID);
    }
    uint32_t id = 0;
    for (unsigned i = 0; i < 4; ++i) {
        id |= (uint32_t)value[1 + i] << (8 * i);
    }
    const uint8_t index = value[5];
    const uint8_t count = value[6];
    const size_t chunk = length - ISLET_FRAME_HEADER;
    if (!id || index >= count || count > MAX_PARTS) {
        return discard(rx, ISLET_FRAME_INVALID);
    }

    if (index == 0) {
        if (count > 1 && (chunk < MIN_CHUNK || (count - 1u) * chunk >= ISLET_FRAME_MAX_MESSAGE)) {
            return discard(rx, ISLET_FRAME_INVALID);
        }
        rx->transfer_id = id;
        rx->count = count;
        rx->next = 0;
        rx->chunk_length = chunk;
        rx->length = 0;
    }
    if (rx->count != count || rx->transfer_id != id || rx->next != index) {
        return discard(rx, ISLET_FRAME_OUT_OF_ORDER);
    }
    const bool last = index + 1u == count;
    if (chunk > rx->chunk_length || (!last && chunk != rx->chunk_length) ||
        rx->length + chunk > ISLET_FRAME_MAX_MESSAGE) {
        return discard(rx, ISLET_FRAME_INVALID);
    }
    memcpy(rx->payload + rx->length, value + ISLET_FRAME_HEADER, chunk);
    rx->length += chunk;
    ++rx->next;
    if (last) {
        rx->count = 0;
        return ISLET_FRAME_COMPLETE;
    }
    return ISLET_FRAME_MORE;
}
