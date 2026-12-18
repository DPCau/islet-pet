#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define COMPANION_TLS_FRAME 0xa2
#define COMPANION_MAX_PAYLOAD 16384

typedef int (*companion_write_fn)(uint32_t generation, const uint8_t *data, size_t size);
void companion_secure_start(companion_write_fn write);
bool companion_secure_receive(uint32_t generation, const uint8_t *data, size_t size);
void companion_secure_disconnect(uint32_t generation);
void companion_secure_approve(void);
void companion_secure_forget(void);
bool companion_secure_send(uint8_t type, const uint8_t *bytes, size_t length);
