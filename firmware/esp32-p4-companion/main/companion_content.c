#include "src/misc/cache/instance/lv_image_cache.h"
#include "companion_content.h"
#include "companion_secure.h"
#include "touch_self_test.h"
#include "board.h"
#include "esp_heap_caps.h"
#include "esp_partition.h"
#include "esp_log.h"
#include "psa/crypto.h"
#include "zlib.h"
#include <stdlib.h>
#include <string.h>
#include <stdio.h>

#define CACHE_OFFSET 0x1000000u
#define CACHE_SIZE 0x800000u
#define CACHE_HEADER 4096u
#define CACHE_OWNER (CACHE_SIZE - CACHE_HEADER)
#define PET_LIMIT (CACHE_OWNER - CACHE_HEADER)
#define MAX_FRAMES 128

static const esp_partition_t *s_partition;
static const uint8_t k_magic[] = {'I','P','E','T','0','0','0','1'};
static const uint8_t k_owner[] = {'I','P','E','T','C','A','C','H','E','0','0','1'};
static bool s_initialised;
static uint8_t *s_active, *s_stage, *s_pixels;
static uint8_t s_digest[32], s_target[32];
static size_t s_have, s_size, s_active_size;
static unsigned s_percent;
static bool s_memory_only, s_failed;
static lv_image_dsc_t s_image;
static int s_drawn = -1;
static unsigned s_last_mood = 5;
static uint32_t s_motion_start;

typedef struct {
    uint16_t width, height;
    uint8_t base[5], count[5], fps[5];
    char name[256];
    size_t name_bitmap, name_size;
    size_t offsets[MAX_FRAMES];
    size_t sizes[MAX_FRAMES];
} pack_t;
static pack_t s_pack, s_preview;

static uint16_t le16(const uint8_t *p) { return p[0] | ((uint16_t)p[1] << 8); }
static uint32_t le32(const uint8_t *p) { return p[0] | ((uint32_t)p[1] << 8) | ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24); }
static void put32(uint8_t *p, uint32_t n) { for (unsigned i=0;i<4;i++) p[i] = (uint8_t)(n >> (8*i)); }
static void *external(size_t size) { return heap_caps_malloc(size, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT); }

static bool hash_matches(const uint8_t *data, size_t size, const uint8_t *digest)
{
    uint8_t computed[32];
    size_t length = 0;
    return psa_hash_compute(PSA_ALG_SHA_256, data, size, computed, sizeof(computed), &length) == PSA_SUCCESS &&
           length == sizeof(computed) && memcmp(computed, digest, sizeof(computed)) == 0;
}

static bool parse(const uint8_t *data, size_t size, pack_t *pack, bool preview)
{
    if (size < 20 || (data[0] != 1 && data[0] != 2)) return false;
    const uint16_t w = le16(data + 1), h = le16(data + 3);
    if (!w || !h || w > 288 || h > 264 || (w & 1u)) return false;
    const unsigned name_len = data[5];
    if (!name_len || 16 + name_len > size || memchr(data + 16, 0, name_len)) return false;
    memset(pack, 0, sizeof(*pack));
    memcpy(pack->name, data + 16, name_len);
    pack->width = w;
    pack->height = h;
    size_t frame = 0, offset = 16 + name_len;
    for (unsigned m = 0; m < 5; ++m) {
        pack->base[m] = (uint8_t)frame;
        pack->count[m] = data[6 + 2*m];
        pack->fps[m] = data[7 + 2*m];
        if (!pack->count[m] || !pack->fps[m] || pack->fps[m] > 30 || frame + pack->count[m] > MAX_FRAMES) return false;
        for (unsigned i=0; i<pack->count[m]; ++i, ++frame) {
            if (size - offset < 4) return false;
            size_t len = le32(data + offset);
            offset += 4;
            if (!len || len > size - offset) return false;
            pack->offsets[frame] = offset;
            pack->sizes[frame] = len;
            offset += len;
            if (preview) return true;
        }
    }
    if (data[0] == 1) return offset == size;
    if (size - offset <= 5 || le16(data + offset) != 224 || le16(data + offset + 2) != 25) return false;
    pack->name_bitmap = offset + 5;
    pack->name_size = size - offset - 5;
    return true;
}

static bool decode_frame(const uint8_t *data, const pack_t *pack, unsigned index, uint8_t *pixels)
{
    unsigned long size = (unsigned long)pack->width * pack->height * 3;
    return uncompress(pixels, &size, data + pack->offsets[index], pack->sizes[index]) == Z_OK &&
        size == (unsigned long)pack->width * pack->height * 3;
}

static bool erased(size_t begin, size_t end)
{
    uint8_t buf[512];
    for (size_t off = begin; off < end; off += sizeof(buf)) {
        const size_t length = end - off < sizeof(buf) ? end - off : sizeof(buf);
        if (esp_partition_read(s_partition, off, buf, length) != ESP_OK) return false;
        for (size_t i = 0; i < length; ++i) if (buf[i] != 0xff) return false;
    }
    return true;
}

static bool claim_cache(bool legacy)
{
    uint8_t owner[sizeof(k_owner)];
    if (esp_partition_read(s_partition, CACHE_OWNER, owner, sizeof(owner)) != ESP_OK) return false;
    if (!memcmp(owner, k_owner, sizeof(owner))) return true;
    /* An interrupted first marker write is recoverable while the payload is still empty. */
    for (size_t i = 0; i < sizeof(owner); ++i) if ((owner[i] & k_owner[i]) != k_owner[i]) return false;
    if ((!legacy && !erased(0, CACHE_OWNER)) || !erased(CACHE_OWNER + sizeof(owner), CACHE_SIZE)) return false;
    return esp_partition_write(s_partition, CACHE_OWNER, k_owner, sizeof(k_owner)) == ESP_OK &&
        esp_partition_read(s_partition, CACHE_OWNER, owner, sizeof(owner)) == ESP_OK &&
        !memcmp(owner, k_owner, sizeof(owner));
}

static void load_cache(void)
{
    if (s_initialised) return;
    s_initialised = true;
    if (esp_partition_register_external(NULL, CACHE_OFFSET, CACHE_SIZE, "islet_pet", ESP_PARTITION_TYPE_DATA,
        (esp_partition_subtype_t)0x40, &s_partition) != ESP_OK) return;
    uint8_t header[48];
    if (esp_partition_read(s_partition, 0, header, sizeof(header)) != ESP_OK) { s_partition = NULL; return; }
    const size_t length = le32(header + 8);
    const bool legacy = !memcmp(header, k_magic, sizeof(k_magic));
    if (!claim_cache(legacy && length <= PET_LIMIT)) { s_partition = NULL; return; }
    if (!legacy || !length || length > PET_LIMIT || le32(header + 44) != 0u) return;
    uint8_t *data = external(length);
    if (!data) return;
    pack_t pack;
    if (esp_partition_read(s_partition, CACHE_HEADER, data, length) == ESP_OK &&
        hash_matches(data, length, header + 12) && parse(data, length, &pack, false) && board_display_lock()) {
        s_active = data;
        s_active_size = length;
        s_pack = pack;
        s_drawn = -1;
        memcpy(s_digest, header + 12, 32);
        board_display_unlock();
        return;
    }
    free(data);
}

static bool persist(const uint8_t *data, size_t size, const uint8_t *digest)
{
    if (!s_partition) return false;
    uint8_t header[48];
    memcpy(header, k_magic, 8);
    put32(header + 8, (uint32_t)size);
    memcpy(header + 12, digest, 32);
    put32(header + 44, 0);
    /* The separate ownership sector survives interruption of any replacement. */
    if (esp_partition_erase_range(s_partition, 0, CACHE_HEADER) != ESP_OK ||
        esp_partition_write(s_partition, 0, header, 44) != ESP_OK) return false;
    const size_t padded = (size + CACHE_HEADER - 1) & ~(CACHE_HEADER - 1u);
    uint8_t readback[512];
    for (size_t off = 0; off < padded; off += CACHE_HEADER) {
        size_t n = size - off;
        if (n > CACHE_HEADER) n = CACHE_HEADER;
        if (esp_partition_erase_range(s_partition, CACHE_HEADER + off, CACHE_HEADER) != ESP_OK ||
            esp_partition_write(s_partition, CACHE_HEADER + off, data + off, n) != ESP_OK) return false;
    }
    for (size_t off = 0; off < size; off += sizeof(readback)) {
        const size_t n = size - off < sizeof(readback) ? size - off : sizeof(readback);
        if (esp_partition_read(s_partition, CACHE_HEADER + off, readback, n) != ESP_OK ||
            memcmp(data + off, readback, n)) return false;
    }
    return esp_partition_write(s_partition, 44, header + 44, 4) == ESP_OK &&
        esp_partition_read(s_partition, 0, readback, sizeof(header)) == ESP_OK &&
        !memcmp(header, readback, sizeof(header));
}

static bool reply(uint8_t type, const uint8_t *hash, uint32_t number)
{
    uint8_t message[36];
    memcpy(message, hash, 32);
    put32(message + 32, number);
    return companion_secure_send(type, message, sizeof(message));
}

static bool pet_message(uint8_t type, const uint8_t *data, size_t size)
{
    if (size < 32) return false;
    if (type == 10) {
        if (size != 36) return false;
        const size_t length = le32(data + 32);
        if (!length || length > PET_LIMIT) return false;
        load_cache();
        if (s_active && s_active_size == length && !memcmp(s_digest, data, 32)) {
            ESP_LOGI("companion_pet", "Pet cache hit");
            if (board_display_lock()) {
                free(s_stage); s_stage = NULL; s_size = s_have = 0; s_drawn = -1; s_failed = false;
                board_display_unlock();
            }
            return reply(14, data, 0);
        }
        if (!s_stage || s_size != length || memcmp(s_target, data, 32)) {
            if (!board_display_lock()) return false;
            free(s_stage);
            s_stage = external(length);
            s_have = 0;
            s_size = length;
            s_preview.width = 0;
            s_percent = 0;
            s_failed = false;
            s_drawn = -1;
            memcpy(s_target, data, 32);
            board_display_unlock();
        }
        return s_stage ? reply(11, data, (uint32_t)s_have) : reply(14, data, 1);
    }
    if (!s_stage || memcmp(data, s_target, 32)) return true;
    if (type == 12) {
        if (size <= 40 || le32(data + 32) != s_have || size - 40 > s_size - s_have ||
            crc32(0, data + 40, size - 40) != le32(data + 36)) return false;
        if (!board_display_lock()) return false;
        memcpy(s_stage + s_have, data + 40, size - 40);
        s_have += size - 40;
        s_percent = (unsigned)(100 * s_have / s_size);
        if (!s_preview.width) {
            pack_t preview;
            if (parse(s_stage, s_have, &preview, true)) {
                uint8_t *trial = external((size_t)preview.width * preview.height * 3);
                if (trial && decode_frame(s_stage, &preview, 0, trial)) { s_preview = preview; s_drawn = -1; }
                free(trial);
            }
        }
        board_display_unlock();
        return reply(11, data, (uint32_t)s_have);
    }
    if (type == 13 && size == 32 && s_have == s_size) {
        pack_t pack;
        if (!hash_matches(s_stage, s_size, data) || !parse(s_stage, s_size, &pack, false)) return false;
        uint8_t *verify = external((size_t)pack.width * pack.height * 3);
        if (!verify) return false;
        bool valid = true;
        for (unsigned i=0;i<(unsigned)pack.base[4]+pack.count[4];++i) {
            if (!decode_frame(s_stage, &pack, i, verify)) { valid=false; break; }
        }
        free(verify);
        if (!valid) return false;
        const bool persisted = persist(s_stage, s_size, data);
        ESP_LOGI("companion_pet", "Pet received (%u bytes), persisted=%d", (unsigned)s_size, persisted);
        if (!board_display_lock()) return false;
        free(s_active);
        s_active = s_stage;
        s_stage = NULL;
        s_active_size = s_size;
        memcpy(s_digest, data, 32);
        s_pack = pack;
        s_memory_only = !persisted;
        s_drawn = -1;
        board_display_unlock();
        return reply(14, data, persisted ? 0 : 2);
    }
    return false;
}

bool companion_content_receive(uint8_t type, const uint8_t *data, size_t size)
{
    if (type >= 10 && type <= 13) return pet_message(type, data, size);
    if (!board_display_lock()) return false;
    bool handled = true;
    if (type == 16 && size == 0) {
        free(s_stage); s_stage = NULL; s_size = s_have = 0; s_drawn = -1;
        s_failed = true;
    } else handled = islet_ui_companion_message(type, data, size);
    board_display_unlock();
    return handled;
}

void companion_content_disconnect(void) { /* Keep staged bytes for a same-digest reconnect. */ }

void companion_content_name(lv_obj_t *target)
{
    static lv_image_dsc_t image;
    static uint8_t pixels[224 * 25];
    static uint8_t previous[32];
    static bool valid;
    if (!s_active || !s_pack.name_size) { lv_obj_add_flag(target, LV_OBJ_FLAG_HIDDEN); return; }
    if (!valid || memcmp(previous, s_digest, sizeof(previous))) {
        uint8_t bits[28 * 25];
        unsigned long size = sizeof(bits);
        valid = uncompress(bits, &size, s_active + s_pack.name_bitmap, s_pack.name_size) == Z_OK && size == sizeof(bits);
        if (!valid) { lv_obj_add_flag(target, LV_OBJ_FLAG_HIDDEN); return; }
        for (unsigned i = 0; i < sizeof(pixels); ++i) pixels[i] = bits[i / 8] & (128u >> (i % 8)) ? 255 : 0;
        memcpy(previous, s_digest, sizeof(previous));
        image = (lv_image_dsc_t){.header={.magic=LV_IMAGE_HEADER_MAGIC,.cf=LV_COLOR_FORMAT_A8,.w=224,.h=25,.stride=224},
            .data_size=sizeof(pixels), .data=pixels};
        lv_image_cache_drop(&image);
        lv_image_set_src(target, &image);
        lv_obj_invalidate(target);
    }
    lv_obj_remove_flag(target, LV_OBJ_FLAG_HIDDEN);
}

void companion_content_tick(lv_obj_t *pet, lv_obj_t *settings_pet, lv_obj_t *status, unsigned mood, bool reduced)
{
    char line[64];
    const bool downloading = s_stage != NULL;
    if (downloading) snprintf(line, sizeof(line), "正在同步动作 %u%%", s_percent);
    else if (s_failed) snprintf(line, sizeof(line), "同步失败，稍后重试");
    else if (s_memory_only) snprintf(line, sizeof(line), "形象已同步 · 仅本次连接");
    else line[0] = 0;
    if (strcmp(lv_label_get_text(status), line)) lv_label_set_text(status, line);
    const bool preview = downloading && s_preview.width;
    const uint8_t *bytes = preview ? s_stage : s_active;
    if (!bytes) { lv_obj_add_flag(pet, LV_OBJ_FLAG_HIDDEN); return; }
    const pack_t *pack = preview ? &s_preview : &s_pack;
    if (!s_pixels) s_pixels = external(288u * 264u * 3u);
    if (!s_pixels) return;
    if (mood > 4 || preview) mood = 0;
    if (mood != s_last_mood || s_drawn < 0) { s_last_mood = mood; s_motion_start = lv_tick_get(); }
    unsigned frame = (preview || reduced) ? 0 : lv_tick_elaps(s_motion_start) * pack->fps[mood] / 1000;
    unsigned offset = pack->base[mood];
    if (mood == 3 && frame >= pack->count[mood]) { offset = 0; frame = (frame - pack->count[3]) % pack->count[0]; }
    else if (mood == 4 && frame >= pack->count[mood]) frame = pack->count[mood] - 1;
    else frame %= pack->count[mood];
    const unsigned index = offset + frame;
    if (s_drawn != (int)index && decode_frame(bytes, pack, index, s_pixels)) {
        s_image.header = (lv_image_header_t){.magic=LV_IMAGE_HEADER_MAGIC, .cf=LV_COLOR_FORMAT_RGB565A8,
            .w=pack->width, .h=pack->height, .stride=pack->width*2u};
        s_image.data_size = (uint32_t)pack->width * pack->height * 3u;
        s_image.data = s_pixels;
        lv_image_cache_drop(&s_image);
        lv_image_set_src(pet, &s_image);
        lv_obj_align(pet, LV_ALIGN_CENTER, 0, -14);
        lv_obj_invalidate(pet);
        if (settings_pet) { lv_image_set_src(settings_pet, &s_image); lv_obj_invalidate(settings_pet); }
        s_drawn = (int)index;
    }
    lv_obj_remove_flag(pet, LV_OBJ_FLAG_HIDDEN);
}
