#ifndef ISLET_SNAPSHOT_DEMO_H
#define ISLET_SNAPSHOT_DEMO_H

#include "device_receiver.h"

typedef struct {
    islet_device_rx_t receiver;
    uint64_t revision;
    size_t sample;
} islet_snapshot_demo_t;

/* Local fixture only. No incoming data or outgoing ACKs leave this module. */
bool islet_snapshot_demo_open(islet_snapshot_demo_t *demo, islet_snapshot_apply_fn apply, void *context);
void islet_snapshot_demo_close(islet_snapshot_demo_t *demo);
bool islet_snapshot_demo_next(islet_snapshot_demo_t *demo);

#endif
