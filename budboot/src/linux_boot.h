#ifndef LINUX_BOOT_H
#define LINUX_BOOT_H

#include <stdint.h>
#include "linux_boot.h"

#define LINUX_BOOT_FLAG        0xAA55
#define LINUX_HDRS_MAGIC       0x53726448U
#define LINUX_KERNEL_LOAD_ADDR 0x00100000ULL
#define LINUX_2_4_INITRD_MAX   0x37FFFFFFU
#define VIDEO_TYPE_VLFB        0x23
#define LOADED_HIGH            (1 << 0)

#define E820_MAX_ENTRIES 32

#define E820_RAM         1
#define E820_RESERVED    2
#define E820_ACPI        3
#define E820_NVS         4


typedef struct __attribute__((packed)) {
    uint8_t  orig_x;             /* 0x00 */
    uint8_t  orig_y;             /* 0x01 */
    uint16_t ext_mem_k;          /* 0x02 */
    uint16_t orig_video_page;    /* 0x04 */
    uint8_t  orig_video_mode;    /* 0x06 */
    uint8_t  orig_video_cols;    /* 0x07 */
    uint16_t unused2;            /* 0x08 */
    uint16_t orig_video_ega_bx;  /* 0x0A */
    uint16_t unused3;            /* 0x0C */
    uint8_t  orig_video_lines;   /* 0x0E */
    uint8_t  orig_video_isVGA;   /* 0x0F */
    uint16_t orig_video_points;  /* 0x10 */

    uint16_t lfb_width;          /* 0x12 */
    uint16_t lfb_height;         /* 0x14 */
    uint16_t lfb_depth;          /* 0x16 */
    uint32_t lfb_base;           /* 0x18 */
    uint32_t lfb_size;           /* 0x1C */
    uint16_t cl_magic;           /* 0x20 */
    uint16_t cl_offset;          /* 0x22 */
    uint16_t lfb_linelength;     /* 0x24 */
    uint8_t  red_size;           /* 0x26 */
    uint8_t  red_pos;            /* 0x27 */
    uint8_t  green_size;         /* 0x28 */
    uint8_t  green_pos;          /* 0x29 */
    uint8_t  blue_size;          /* 0x2A */
    uint8_t  blue_pos;           /* 0x2B */
    uint8_t  rsvd_size;          /* 0x2C */
    uint8_t  rsvd_pos;           /* 0x2D */
    uint16_t vesapm_seg;         /* 0x2E */
    uint16_t vesapm_off;         /* 0x30 */
    uint16_t pages;              /* 0x32 */
    uint16_t vesa_attributes;    /* 0x34 */
    uint32_t capabilities;       /* 0x36 */
    uint8_t  _reserved[6];       /* 0x3A */
} linux_screen_info;

typedef struct __attribute__((packed)) {
    uint8_t  setup_sects;        /* 0x1F1 */
    uint16_t root_flags;         /* 0x1F2 */
    uint32_t syssize;            /* 0x1F4 */
    uint16_t ram_size;           /* 0x1F8 */
    uint16_t vid_mode;           /* 0x1FA */
    uint16_t root_dev;           /* 0x1FC */
    uint16_t boot_flag;          /* 0x1FE */
    uint16_t jump;               /* 0x200 */
    uint32_t header;             /* 0x202 */
    uint16_t version;            /* 0x206 */
    uint32_t realmode_swtch;     /* 0x208 */
    uint16_t start_sys_seg;      /* 0x20C */
    uint16_t kernel_version;     /* 0x20E */
    uint8_t  type_of_loader;     /* 0x210 */
    uint8_t  loadflags;          /* 0x211 */
    uint16_t setup_move_size;    /* 0x212 */
    uint32_t code32_start;       /* 0x214 */
    uint32_t ramdisk_image;      /* 0x218 */
    uint32_t ramdisk_size;       /* 0x21C */
    uint32_t bootsect_kludge;    /* 0x220 */
    uint16_t heap_end_ptr;       /* 0x224 */
    uint16_t pad1;               /* 0x226 */
    uint32_t cmd_line_ptr;       /* 0x228 */
    uint32_t initrd_addr_max;    /* 0x22C */
} linux_setup_header;

typedef struct __attribute__((packed)) {
    uint64_t addr;
    uint64_t size;
    uint32_t type;
} linux_e820_entry;

typedef struct __attribute__((packed)) {
    linux_screen_info  screen_info;      /* 0x000 - 0x03F */
    uint8_t            _pad1[0x1E8 - sizeof(linux_screen_info)];
    uint8_t            e820_entries;     /* 0x1E8 */
    uint8_t            _pad2[0x1F1 - 0x1E9];
    linux_setup_header hdr;              /* 0x1F1 - 0x22F */
    uint8_t            _pad3[0x2D0 - 0x1F1 - sizeof(linux_setup_header)];
    linux_e820_entry   e820_map[E820_MAX_ENTRIES]; /* 0x2D0 - 0x54F */
    uint8_t            _pad4[0x1000 - 0x2D0 - sizeof(linux_e820_entry) * E820_MAX_ENTRIES];
} linux_boot_params;

#endif // LINUX_BOOT_H
