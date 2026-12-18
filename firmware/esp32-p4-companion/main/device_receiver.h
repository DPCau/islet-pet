#ifndef ISLET_DEVICE_RECEIVER_H
#define ISLET_DEVICE_RECEIVER_H

#include "device_frames.h"
#include "device_snapshot.h"

typedef bool (*islet_snapshot_apply_fn)(void *context, const islet_snapshot_t *snapshot);

typedef enum {
    ISLET_DEVICE_RX_REJECTED,
    ISLET_DEVICE_RX_MORE,
    ISLET_DEVICE_RX_RETRY,
    ISLET_DEVICE_RX_ACK,
} islet_device_rx_result_t;

typedef struct {
    islet_frame_rx_t frames;
    islet_snapshot_t newest;
    size_t value_limit;
    islet_snapshot_apply_fn apply;
    void *context;
    bool applied;
} islet_device_rx_t;

typedef struct {
    uint8_t payload[ISLET_SNAPSHOT_ACK_MAX_BYTES];
    size_t length;
} islet_device_ack_t;

/* Caller owns this state and must serialize access. Open only after transport
 * verification; this layer does not authenticate anything. Call close on
 * disconnect and drop old-link traffic before feeding a new session. Open
 * replaces old state even if setup fails. The callback must be synchronous,
 * not reenter this API, and return false without committing display state.
 */
bool islet_device_rx_open(islet_device_rx_t *rx, size_t value_limit,
                          islet_snapshot_apply_fn apply, void *context);
void islet_device_rx_close(islet_device_rx_t *rx);

/* rx must have been zero initialized or opened. Input, ack, and rx must not
 * alias. ACK is an unframed JSON response; length is zero on all other results.
 * RETRY means the caller's apply callback did not commit the current snapshot.
 */
islet_device_rx_result_t islet_device_rx_push(islet_device_rx_t *rx, const uint8_t *value,
                                             size_t length, islet_device_ack_t *ack);

#endif
