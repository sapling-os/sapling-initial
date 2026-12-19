#include "efi.h"
#include "linux_boot.h"

void* memset(void* dst, int val, UINTN n) {
    uint8_t* d = (uint8_t*)dst;
    for (UINTN i = 0; i < n; i++) {
        d[i] = (uint8_t)val;
    }
    return dst;
}

void* memcpy(void* dst, const void* src, UINTN n) {
    uint8_t* d = (uint8_t*)dst;
    const uint8_t* s = (const uint8_t*)src;
    for (UINTN i = 0; i < n; i++) {
        d[i] = s[i];
    }
    return dst;
}

static void mask_to_pos_size(uint32_t mask, uint8_t* pos, uint8_t* size) {
    if (mask == 0) {
        *pos = 0;
        *size = 0;
        return;
    }
    uint8_t p = 0;
    while ((mask & 1U) == 0) {
        mask >>= 1;
        p++;
    }
    uint8_t s = 0;
    while ((mask & 1U) != 0) {
        mask >>= 1;
        s++;
    }
    *pos = p;
    *size = s;
}

static void fill_screen_info_from_gop(EFI_BOOT_SERVICES* bs, linux_screen_info* si) {
    EFI_GUID gop_guid = EFI_GRAPHICS_OUTPUT_PROTOCOL_GUID;
    EFI_GRAPHICS_OUTPUT_PROTOCOL* gop = 0;

    if (EFI_ERROR(bs->LocateProtocol(&gop_guid, 0, (void**)&gop)) || !gop || !gop->Mode) {
        return;
    }

    EFI_GRAPHICS_OUTPUT_MODE_INFORMATION* info = gop->Mode->Info;
    if (info->PixelFormat == PixelBltOnly) return;

    if (gop->Mode->FrameBufferBase > 0xFFFFFFFFULL) return; // make sure it's 32 bits

    si->orig_video_isVGA = VIDEO_TYPE_VLFB;
    si->capabilities    |= 2;
    si->lfb_width        = (uint16_t)info->HorizontalResolution;
    si->lfb_height       = (uint16_t)info->VerticalResolution;
    si->lfb_depth        = 32;
    si->lfb_base         = (uint32_t)gop->Mode->FrameBufferBase;
    si->lfb_size         = (uint32_t)((gop->Mode->FrameBufferSize + 0xFFFFULL) >> 16);
    si->lfb_linelength   = (uint16_t)(info->PixelsPerScanLine * 4);

    if (info->PixelFormat == PixelBlueGreenRedReserved8BitPerColor) {
        si->blue_size = 8;  si->blue_pos  = 0;
        si->green_size = 8; si->green_pos = 8;
        si->red_size = 8;   si->red_pos   = 16;
        si->rsvd_size = 8;  si->rsvd_pos  = 24;
    } else if (info->PixelFormat == PixelRedGreenBlueReserved8BitPerColor) {
        si->red_size = 8;   si->red_pos   = 0;
        si->green_size = 8; si->green_pos = 8;
        si->blue_size = 8;  si->blue_pos  = 16;
        si->rsvd_size = 8;  si->rsvd_pos  = 24;
    } else if (info->PixelFormat == PixelBitMask) {
        mask_to_pos_size(info->PixelInformation.RedMask,      &si->red_pos,   &si->red_size);
        mask_to_pos_size(info->PixelInformation.GreenMask,    &si->green_pos, &si->green_size);
        mask_to_pos_size(info->PixelInformation.BlueMask,     &si->blue_pos,  &si->blue_size);
        mask_to_pos_size(info->PixelInformation.ReservedMask, &si->rsvd_pos,  &si->rsvd_size);
    }
}

static void print(EFI_SYSTEM_TABLE* st, const CHAR16* s) {
    st->ConOut->OutputString(st->ConOut, (CHAR16 *)s);
}

static void print_hex(EFI_SYSTEM_TABLE *st, uint64_t val) {
    static const CHAR16 hex[] = L"0123456789ABCDEF";
    CHAR16 buf[19];
    buf[0] = L'0';
    buf[1] = L'x';
    for (int i = 0; i < 16; i++) {
        buf[2 + i] = hex[(val >> ((15 - i) * 4)) & 0xF];
    }
    buf[18] = 0;
    print(st, buf);
}

static inline void outb(uint16_t port, uint8_t val) {
    __asm__ volatile ("outb %0, %1" : : "a"(val), "Nd"(port));
}

static inline uint8_t inb(uint16_t port) {
    uint8_t val;
    __asm__ volatile ("inb %1, %0" : "=a"(val) : "Nd"(port));
    return val;
}

static void serial_putc(char c) {
    /* An absent or stalled COM1 must never block the kernel handoff. */
    static int disabled;
    if (disabled) return;
    for (unsigned i = 0; i < 65536; i++) {
        uint8_t status = inb(0x3FD);
        if (status == 0xff) break;
        if (status & 0x20) {
            outb(0x3F8, (uint8_t)c);
            return;
        }
    }
    disabled = 1;
}

/* White squares at top right survive the loss of the UEFI console. */
static void boot_mark(linux_screen_info *si, unsigned stage) {
    if (!si->lfb_base || si->lfb_depth != 32 || si->lfb_width < 64 ||
        si->lfb_height < 16 || si->lfb_linelength < si->lfb_width * 4) return;
    for (unsigned y = 4; y < 16; y++) {
        volatile uint32_t *row = (volatile uint32_t *)((UINTN)si->lfb_base +
                                                       y * si->lfb_linelength);
        unsigned start = si->lfb_width - 60 + stage * 18;
        for (unsigned x = 0; x < 12; x++) row[start + x] = 0x00ffffff;
    }
}

static void serial_puts(const char* s) {
    while (*s) {
        if (*s == '\n') serial_putc('\r');
        serial_putc(*s++);
    }
}

static void serial_hex(uint64_t val) {
    static const char hex[] = "0123456789ABCDEF";
    serial_puts("0x");
    for (int i = 0; i < 16; i++) {
        serial_putc(hex[(val >> ((15 - i) * 4)) & 0xF]);
    }
}

static uint32_t uefi_to_e820_type(uint32_t uefi_type) {
    switch (uefi_type) {
        case EfiLoaderCode:
        case EfiLoaderData:
        case EfiBootServicesCode:
        case EfiBootServicesData:
        case EfiConventionalMemory:
            return E820_RAM;
        case EfiACPIReclaimMemory:
            return E820_ACPI;
        case EfiACPIMemoryNVS:
            return E820_NVS;
        default:
            return E820_RESERVED;
    }
}

static void build_e820_map(
    uint8_t* mmap_buf,
    UINTN mmap_size,
    UINTN desc_size,
    linux_boot_params* bp
) {
    /* Extract raw entries first so we can sort by base address */
    linux_e820_entry raw[128];
    UINTN raw_count = 0;

    for (UINTN off = 0; off + desc_size <= mmap_size && raw_count < 128; off += desc_size) {
        EFI_MEMORY_DESCRIPTOR* d = (EFI_MEMORY_DESCRIPTOR*)(mmap_buf + off);
        if (d->NumberOfPages == 0) continue;

        raw[raw_count].addr = d->PhysicalStart;
        raw[raw_count].size = d->NumberOfPages * EFI_PAGE_SIZE;
        raw[raw_count].type = uefi_to_e820_type(d->Type);
        raw_count++;
    }

    for (UINTN i = 1; i < raw_count; i++) {
        linux_e820_entry key = raw[i];
        UINTN j = i;
        while (j > 0 && raw[j - 1].addr > key.addr) {
            raw[j] = raw[j - 1];
            j--;
        }
        raw[j] = key;
    }

    uint8_t out_count = 0;
    for (UINTN i = 0; i < raw_count; i++) {
        if (out_count > 0) {
            linux_e820_entry* prev = &bp->e820_map[out_count - 1];
            if (prev->type == raw[i].type && (prev->addr + prev->size) == raw[i].addr) {
                prev->size += raw[i].size;
                continue;
            }
        }
        if (out_count >= E820_MAX_ENTRIES) break;
        bp->e820_map[out_count++] = raw[i];
    }

    bp->e820_entries = out_count;
}

static EFI_STATUS open_root_volume(
    EFI_HANDLE ImageHandle,
    EFI_BOOT_SERVICES* bs,
    EFI_FILE_PROTOCOL** out_root
) {
    EFI_GUID loaded_img_guid = EFI_LOADED_IMAGE_PROTOCOL_GUID;
    EFI_LOADED_IMAGE_PROTOCOL* loaded_img = 0;
    EFI_STATUS status = bs->HandleProtocol(ImageHandle, &loaded_img_guid, (void **)&loaded_img);
    if (EFI_ERROR(status)) return status;

    EFI_GUID fs_guid = EFI_SIMPLE_FILE_SYSTEM_PROTOCOL_GUID;
    EFI_SIMPLE_FILE_SYSTEM_PROTOCOL* fs = 0;
    status = bs->HandleProtocol(loaded_img->DeviceHandle, &fs_guid, (void **)&fs);
    if (EFI_ERROR(status)) return status;

    return fs->OpenVolume(fs, out_root);
}

static EFI_STATUS load_file(
    EFI_BOOT_SERVICES* bs,
    EFI_FILE_PROTOCOL* root,
    const CHAR16* path,
    EFI_PHYSICAL_ADDRESS* out_addr,
    UINTN* out_size
) {
    EFI_FILE_PROTOCOL* file = 0;
    EFI_STATUS status = root->Open(root, &file, (CHAR16*)path, EFI_FILE_MODE_READ, 0);
    if (EFI_ERROR(status)) return status;

    uint64_t info_buf[64];
    UINTN info_size = sizeof(info_buf);
    EFI_GUID info_guid = EFI_FILE_INFO_ID;
    status = file->GetInfo(file, &info_guid, &info_size, info_buf);
    if (EFI_ERROR(status)) {
        file->Close(file);
        return status;
    }

    EFI_FILE_INFO* info = (EFI_FILE_INFO*)info_buf;
    UINTN file_size = info->FileSize;
    UINTN pages = (file_size + EFI_PAGE_SIZE - 1) / EFI_PAGE_SIZE;
    if (pages == 0) pages = 1;

    EFI_PHYSICAL_ADDRESS phys_addr = 0;
    status = bs->AllocatePages(AllocateAnyPages, EfiLoaderData, pages, &phys_addr);
    if (EFI_ERROR(status)) {
        file->Close(file);
        return status;
    }

    UINTN read_size = file_size;
    status = file->Read(file, &read_size, (void *)(UINTN)phys_addr);
    file->Close(file);
    if (EFI_ERROR(status)) {
        bs->FreePages(phys_addr, pages);
        return status;
    }

    *out_addr = phys_addr;
    *out_size = read_size;
    return EFI_SUCCESS;
}

typedef struct __attribute__((packed)) {
    uint16_t limit;
    uint64_t base;
} gdt_ptr_t;

static __attribute__((noreturn)) void jump_to_linux32(
    EFI_PHYSICAL_ADDRESS trampoline_phys,
    EFI_PHYSICAL_ADDRESS zp_addr,
    EFI_PHYSICAL_ADDRESS kernel_entry
) {
    uint8_t* page = (uint8_t*)(UINTN)trampoline_phys;
    memset(page, 0, EFI_PAGE_SIZE);

    /* 1. Build GDT at trampoline_phys + 0x000 matching Linux 2.4 selectors */
    uint64_t* gdt = (uint64_t*)(page + 0x000);
    gdt[0] = 0x0000000000000000ULL; /* 0x00: Null descriptor */
    gdt[1] = 0x0000000000000000ULL; /* 0x08: Unused */
    gdt[2] = 0x00CF9A000000FFFFULL; /* 0x10: 32-bit flat code (__KERNEL_CS) */
    gdt[3] = 0x00CF92000000FFFFULL; /* 0x18: 32-bit flat data (__KERNEL_DS) */

    /* 2. Build GDTR at +0x040 and null IDTR at +0x050 */
    gdt_ptr_t* gdtr = (gdt_ptr_t*)(page + 0x040);
    gdtr->limit = (uint16_t)(sizeof(uint64_t) * 4 - 1);
    gdtr->base  = (uint64_t)trampoline_phys;

    gdt_ptr_t* idtr = (gdt_ptr_t*)(page + 0x050);
    idtr->limit = 0;
    idtr->base  = 0;

    /* 3. Copy 32-bit mode-drop stub to trampoline_phys + 0x080 */
    static const uint8_t stub32_template[] = {
        /*  0 */ 0xFA,                          /* cli */
        /*  1 */ 0xB8, 0x18, 0x00, 0x00, 0x00,  /* mov eax, 0x18 (__KERNEL_DS) */
        /*  6 */ 0x8E, 0xD8,                    /* mov ds, ax */
        /*  8 */ 0x8E, 0xC0,                    /* mov es, ax */
        /* 10 */ 0x8E, 0xE0,                    /* mov fs, ax */
        /* 12 */ 0x8E, 0xE8,                    /* mov gs, ax */
        /* 14 */ 0x8E, 0xD0,                    /* mov ss, ax */
        /* 16 */ 0xBC, 0x00, 0x00, 0x00, 0x00,  /* mov esp, <stack32> (imm32 at +17) */
        /* 21 */ 0x0F, 0x20, 0xC0,              /* mov eax, cr0 */
        /* 24 */ 0x25, 0xFF, 0xFF, 0xFF, 0x7F,  /* and eax, 0x7FFFFFFF (clear PG) */
        /* 29 */ 0x0F, 0x22, 0xC0,              /* mov cr0, eax */
        /* 32 */ 0xB9, 0x80, 0x00, 0x00, 0xC0,  /* mov ecx, 0xC0000080 (IA32_EFER) */
        /* 37 */ 0x0F, 0x32,                    /* rdmsr */
        /* 39 */ 0x25, 0xFF, 0xFE, 0xFF, 0xFF,  /* and eax, 0xFFFFFEFF (clear LME) */
        /* 44 */ 0x0F, 0x30,                    /* wrmsr */
        /* 46 */ 0x0F, 0x20, 0xE0,              /* mov eax, cr4 */
        /* 49 */ 0x83, 0xE0, 0xDF,              /* and eax, 0xFFFFFFDF (clear PAE) */
        /* 52 */ 0x0F, 0x22, 0xE0,              /* mov cr4, eax */
        /* 55 */ 0x66, 0xBA, 0xF8, 0x03,        /* mov dx, 0x3F8 (COM1) */
        /* 59 */ 0xB0, 0x21,                    /* mov al, '!' */
        /* 61 */ 0xEE,                          /* out dx, al */
        /* 62 */ 0x31, 0xDB,                    /* xor ebx, ebx */
        /* 64 */ 0x31, 0xED,                    /* xor ebp, ebp */
        /* 66 */ 0x31, 0xFF,                    /* xor edi, edi */
        /* 68 */ 0xBE, 0x00, 0x00, 0x00, 0x00,  /* mov esi, <zp_addr> (imm32 at +69) */
        /* 73 */ 0xB8, 0x00, 0x00, 0x10, 0x00,  /* mov eax, <kernel_entry> (imm32 at +74) */
        /* 78 */ 0xFF, 0xE0                     /* jmp eax */
    };

    uint8_t* stub_dst = page + 0x080;
    memcpy(stub_dst, stub32_template, sizeof(stub32_template));
    *(uint32_t*)(stub_dst + 17) = (uint32_t)(trampoline_phys + 0xFF0);
    *(uint32_t*)(stub_dst + 69) = (uint32_t)zp_addr;
    *(uint32_t*)(stub_dst + 74) = (uint32_t)kernel_entry;

    uint64_t gdtr_phys = (uint64_t)(trampoline_phys + 0x040);
    uint64_t idtr_phys = (uint64_t)(trampoline_phys + 0x050);
    uint64_t stub_phys = (uint64_t)(trampoline_phys + 0x080);

    /* 4. Clear PCIDE/CET/SMEP/SMAP (keep PAE=0x20), load IDTR/GDT, far-return to CS=0x10 */
    __asm__ volatile (
        "cli\n\t"
        "movq $0x20, %%rax\n\t"
        "movq %%rax, %%cr4\n\t"
        "lidt (%0)\n\t"
        "lgdt (%1)\n\t"
        "pushq $0x10\n\t"
        "pushq %2\n\t"
        ".byte 0x48, 0xcb\n\t"
        :
        : "r"(idtr_phys), "r"(gdtr_phys), "r"(stub_phys)
        : "rax", "memory"
    );

    for(;;){} // unreachable
}


EFI_STATUS _start(EFI_HANDLE ImageHandle, EFI_SYSTEM_TABLE *st) {
    EFI_BOOT_SERVICES* bs = st->BootServices;
    EFI_FILE_PROTOCOL* root = 0;

    print(st, L"Opening boot volume...\r\n");
    EFI_STATUS status = open_root_volume(ImageHandle, bs, &root);
    if (EFI_ERROR(status)) {
        print(st, L"Failed to open volume: ");
        print_hex(st, status);
        print(st, L"\r\n");
        goto halt;
    }

    EFI_PHYSICAL_ADDRESS kernel_buf = 0;
    UINTN kernel_size = 0;
    status = load_file(bs, root, L"linux", &kernel_buf, &kernel_size);
    if (EFI_ERROR(status)) {
        print(st, L"Failed to load linux: ");
        print_hex(st, status);
        print(st, L"\r\n");
        goto halt;
    }

    EFI_PHYSICAL_ADDRESS initrd_buf = 0;
    UINTN initrd_size = 0;
    status = load_file(bs, root, L"initrd", &initrd_buf, &initrd_size);
    if (EFI_ERROR(status)) {
        print(st, L"Failed to load initrd: ");
        print_hex(st, status);
        print(st, L"\r\n");
        goto halt;
    }

    root->Close(root);

    EFI_PHYSICAL_ADDRESS kernel_dest = LINUX_KERNEL_LOAD_ADDR;
    UINTN kernel_pages = (kernel_size + EFI_PAGE_SIZE - 1) / EFI_PAGE_SIZE;
    status = bs->AllocatePages(AllocateAddress, EfiLoaderData, kernel_pages, &kernel_dest);
    if (EFI_ERROR(status)) {
        print(st, L"Failed to allocate 0x100000 for kernel: ");
        print_hex(st, status);
        print(st, L"\r\n");
        goto halt;
    }
    memcpy((void*)(UINTN)kernel_dest, (void*)(UINTN)kernel_buf, kernel_size);
    bs->FreePages(kernel_buf, kernel_pages);

    EFI_PHYSICAL_ADDRESS initrd_dest = LINUX_2_4_INITRD_MAX;
    UINTN initrd_pages = (initrd_size + EFI_PAGE_SIZE - 1) / EFI_PAGE_SIZE;
    status = bs->AllocatePages(AllocateMaxAddress, EfiLoaderData, initrd_pages, &initrd_dest);
    if (EFI_ERROR(status)) {
        print(st, L"Failed to place initrd below 896 MiB: ");
        print_hex(st, status);
        print(st, L"\r\n");
        goto halt;
    }
    memcpy((void*)(UINTN)initrd_dest, (void*)(UINTN)initrd_buf, initrd_size);
    bs->FreePages(initrd_buf, initrd_pages);

    EFI_PHYSICAL_ADDRESS zp_addr = 0x007FFFFFULL;
    status = bs->AllocatePages(AllocateMaxAddress, EfiLoaderData, 2, &zp_addr);
    if (EFI_ERROR(status)) {
        print(st, L"Failed to allocate Zero Page: ");
        print_hex(st, status);
        print(st, L"\r\n");
        goto halt;
    }

    linux_boot_params* bp = (linux_boot_params*)(UINTN)zp_addr;
    memset(bp, 0, sizeof(linux_boot_params));

    char* cmdline_dst = (char*)(UINTN)(zp_addr + EFI_PAGE_SIZE);
    const char* cmdline = "console=ttyS0,115200n8 console=tty0 root=/dev/ram0 rw ramdisk_size=8192 init=/bin/init";
    UINTN cmd_len = 0;
    while (cmdline[cmd_len]) {
        cmdline_dst[cmd_len] = cmdline[cmd_len];
        cmd_len++;
    }
    cmdline_dst[cmd_len] = '\0';

    bp->hdr.type_of_loader = 0xFF;        /* Unassigned custom bootloader */
    bp->hdr.loadflags     |= LOADED_HIGH; /* Kernel loaded at 0x100000 */
    bp->hdr.ramdisk_image  = (uint32_t)initrd_dest;
    bp->hdr.ramdisk_size   = (uint32_t)initrd_size;
    bp->hdr.cmd_line_ptr   = (uint32_t)(zp_addr + EFI_PAGE_SIZE);

    fill_screen_info_from_gop(bs, &bp->screen_info);

    print(st, L"Kernel at ");
    print_hex(st, kernel_dest);
    print(st, L" | Zero Page at ");
    print_hex(st, zp_addr);
    print(st, L" | GOP LFB=");
    print_hex(st, bp->screen_info.lfb_base);
    print(st, L"\r\n");

    UINTN mmap_buf_pages = 4;
    UINTN mmap_buf_size  = mmap_buf_pages * EFI_PAGE_SIZE;
    EFI_PHYSICAL_ADDRESS mmap_phys = 0;
    status = bs->AllocatePages(AllocateAnyPages, EfiLoaderData, mmap_buf_pages, &mmap_phys);
    if (EFI_ERROR(status)) {
        print(st, L"Failed to allocate memory map buffer: ");
        print_hex(st, status);
        print(st, L"\r\n");
        goto halt;
    }

    EFI_PHYSICAL_ADDRESS trampoline_phys = 0x007FFFFFULL;
    status = bs->AllocatePages(AllocateMaxAddress, EfiLoaderCode, 1, &trampoline_phys);
    if (EFI_ERROR(status)) {
        print(st, L"Failed to allocate trampoline page: ");
        print_hex(st, status);
        print(st, L"\r\n");
        goto halt;
    }

    EFI_MEMORY_DESCRIPTOR* mmap = (EFI_MEMORY_DESCRIPTOR*)(UINTN)mmap_phys;
    UINTN mmap_size = 0;
    UINTN map_key = 0;
    UINTN desc_size = 0;
    uint32_t desc_ver = 0;

    boot_mark(&bp->screen_info, 0);
    BOOLEAN exited = 0;
    for (int attempt = 0; attempt < 8; attempt++) {
        mmap_size = mmap_buf_size;
        status = bs->GetMemoryMap(&mmap_size, mmap, &map_key, &desc_size, &desc_ver);
        if (EFI_ERROR(status)) {
            print(st, L"GetMemoryMap failed: ");
            print_hex(st, status);
            print(st, L"\r\n");
            goto halt;
        }

        build_e820_map((uint8_t*)mmap, mmap_size, desc_size, bp);

        status = bs->ExitBootServices(ImageHandle, map_key);
        if (status == EFI_SUCCESS) {
            exited = 1;
            break;
        }
    }

    if (!exited) {
        print(st, L"ExitBootServices failed after retries\r\n");
        goto halt;
    }

    boot_mark(&bp->screen_info, 1);
    serial_puts("Exited UEFI BootServices! E820 entries: ");
    serial_hex(bp->e820_entries);
    serial_puts("\n");
    for (uint8_t i = 0; i < bp->e820_entries; i++) {
        serial_puts("  E820[");
        serial_hex(i);
        serial_puts("] base=");
        serial_hex(bp->e820_map[i].addr);
        serial_puts(" size=");
        serial_hex(bp->e820_map[i].size);
        serial_puts(" type=");
        serial_hex(bp->e820_map[i].type);
        serial_puts("\n");
    }

    serial_puts("Jumping to Linux 2.4 at 0x100000...\n");
    boot_mark(&bp->screen_info, 2);
    jump_to_linux32(trampoline_phys, zp_addr, kernel_dest);

halt:
    for (;;) {
        __asm__ volatile ("hlt");
    }
    return EFI_SUCCESS;
}
