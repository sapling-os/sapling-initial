#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

#define PE32PLUS_MAGIC        0x020B
#define SUBSYSTEM_OFFSET_IN_OPT 0x44
#define SUBSYSTEM_EFI_APP       10

int main(int argc, char **argv) {
    if (argc != 2) {
        fprintf(stderr, "usage: %s <file.efi>\n", argv[0]);
        return 1;
    }

    FILE *f = fopen(argv[1], "r+b");
    if (!f) {
        fprintf(stderr, "error: could not open %s\n", argv[1]);
        return 1;
    }

    uint8_t dos_hdr[64];
    if (fread(dos_hdr, 1, sizeof(dos_hdr), f) != sizeof(dos_hdr)) {
        fprintf(stderr, "error: truncated DOS header\n");
        fclose(f);
        return 1;
    }

    if (dos_hdr[0] != 'M' || dos_hdr[1] != 'Z') {
        fprintf(stderr, "error: missing MZ signature\n");
        fclose(f);
        return 1;
    }

    uint32_t pe_off = (uint32_t)dos_hdr[0x3c] |
                      ((uint32_t)dos_hdr[0x3d] << 8) |
                      ((uint32_t)dos_hdr[0x3e] << 16) |
                      ((uint32_t)dos_hdr[0x3f] << 24);

    uint8_t pe_sig[4];
    if (fseek(f, (long)pe_off, SEEK_SET) != 0 || fread(pe_sig, 1, 4, f) != 4) {
        fprintf(stderr, "error: invalid PE offset\n");
        fclose(f);
        return 1;
    }

    if (pe_sig[0] != 'P' || pe_sig[1] != 'E' || pe_sig[2] != 0 || pe_sig[3] != 0) {
        fprintf(stderr, "error: missing PE signature\n");
        fclose(f);
        return 1;
    }

    long opt_off = (long)pe_off + 4 + 20;
    uint16_t magic = 0;
    if (fseek(f, opt_off, SEEK_SET) != 0 || fread(&magic, sizeof(magic), 1, f) != 1) {
        fprintf(stderr, "error: cannot read optional header magic\n");
        fclose(f);
        return 1;
    }

    if (magic != PE32PLUS_MAGIC) {
        fprintf(stderr, "error: expected PE32+ (0x020B), got 0x%04X\n", magic);
        fclose(f);
        return 1;
    }

    uint16_t subsys = SUBSYSTEM_EFI_APP;
    if (fseek(f, opt_off + SUBSYSTEM_OFFSET_IN_OPT, SEEK_SET) != 0 ||
        fwrite(&subsys, sizeof(subsys), 1, f) != 1) {
        fprintf(stderr, "error: failed writing subsystem\n");
        fclose(f);
        return 1;
    }

    fclose(f);
    return 0;
}
