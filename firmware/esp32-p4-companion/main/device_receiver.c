#include "device_receiver.h"

#include <string.h>

void islet_device_rx_close(islet_device_rx_t *rx)
{
    memset(&rx->frames, 0, sizeof(rx->frames));
    rx->newest = (islet_snapshot_t){0};
    rx->value_limit = 0;
    rx->apply = NULL;
    rx->context = NULL;
    rx->applied = false;
}

bool islet_device_rx_open(islet_device_rx_t *rx, size_t value_limit,
                          islet_snapshot_apply_fn apply, void *context)
{
    islet_device_rx_close(rx);
    if (!apply || value_limit < ISLET_FRAME_MIN_VALUE || value_limit > ISLET_FRAME_MAX_VALUE) {
        return false;
    }
    rx->value_limit = value_limit;
    rx->apply = apply;
    rx->context = context;
    return true;
}

islet_device_rx_result_t islet_device_rx_push(islet_device_rx_t *rx, const uint8_t *value,
                                             size_t length, islet_device_ack_t *ack)
{
    ack->length = 0;
    if (!rx->apply) {
        return ISLET_DEVICE_RX_REJECTED;
    }
    if (length > rx->value_limit) {
        memset(&rx->frames, 0, sizeof(rx->frames));
        return ISLET_DEVICE_RX_REJECTED;
    }
    switch (islet_frame_push(&rx->frames, value, length)) {
    case ISLET_FRAME_MORE:
        return ISLET_DEVICE_RX_MORE;
    case ISLET_FRAME_COMPLETE:
        break;
    default:
        return ISLET_DEVICE_RX_REJECTED;
    }

    islet_snapshot_t candidate;
    if (!islet_snapshot_decode(rx->frames.payload, rx->frames.length, &candidate)) {
        return ISLET_DEVICE_RX_REJECTED;
    }
    if (rx->newest.epoch && (candidate.epoch != rx->newest.epoch || candidate.revision < rx->newest.revision)) {
        return ISLET_DEVICE_RX_REJECTED;
    }
    if (candidate.revision == rx->newest.revision) {
        if (candidate.mood != rx->newest.mood || candidate.unread != rx->newest.unread ||
            candidate.active_sessions != rx->newest.active_sessions) {
            return ISLET_DEVICE_RX_REJECTED;
        }
    } else {
        // Remember the highest version even if display application must retry.
        rx->newest = candidate;
        rx->applied = false;
    }

    size_t ack_length = islet_snapshot_ack(candidate.epoch, candidate.revision, ack->payload, sizeof(ack->payload));
    if (ack_length == 0) {
        return ISLET_DEVICE_RX_REJECTED;
    }
    if (!rx->applied) {
        if (!rx->apply(rx->context, &candidate)) {
            return ISLET_DEVICE_RX_RETRY;
        }
        rx->applied = true;
    }
    ack->length = ack_length;
    return ISLET_DEVICE_RX_ACK;
}
